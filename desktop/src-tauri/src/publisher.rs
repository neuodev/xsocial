//! Publishes the approved comments on LinkedIn through Publora, in the background, for as long
//! as the app runs. Once a minute, or when woken (a comment retried, the Publora settings
//! saved), it publishes the queued comment due earliest, if src/pacing.rs allows one now: in
//! working hours, and a gap after the last. "Post now" skips all of that: it sends its comment
//! at once through [`send`], the same way the publisher does.
//!
//! One comment per check, at most: the gap keeps the next one at least 10 minutes away anyway.
//! A comment that cannot be published is marked failed with the reason, for the user to retry
//! or decline, rather than tried again every minute. Until a Publora key and a LinkedIn
//! connection are saved, comments simply wait in the queue.

use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tokio::sync::Notify;
use tokio::time::{MissedTickBehavior, interval};

use crate::db::{Database, now};
use crate::models::proposals::{Plan, Proposal, Reaction};
use crate::pacing;
use crate::publora::{self, Publora};

/// How often the publisher looks for a due comment. A comment goes out within this long of its
/// time.
const CHECK_EVERY: Duration = Duration::from_secs(60);

pub struct Publisher {
    db: Arc<Database>,
    /// Woken when a comment may be due sooner than the next check.
    wake: Notify,
    /// Told after each comment is published or fails, so the window shows it.
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Publisher {
    /// Starts the publisher on Tauri's async runtime.
    pub fn start(db: Arc<Database>, changed: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let publisher = Arc::new(Self {
            db,
            wake: Notify::new(),
            changed: Box::new(changed),
        });
        let running = publisher.clone();
        tauri::async_runtime::spawn(async move {
            let mut ticks = interval(CHECK_EVERY);
            // After a sleep, check once on waking rather than once per minute slept.
            ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = ticks.tick() => {}
                    _ = running.wake.notified() => {}
                }
                running.publish_due().await;
            }
        });
        publisher
    }

    /// Asks the publisher to check now instead of at the next minute.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    // Takes the action due earliest, if one is due and pacing allows it now: a queued comment,
    // or a reaction or repost planned on the user's settings. Every kind keeps the same gap
    // after the last action of any kind. Does nothing until Publora is set up, or when the
    // database fails (the next check tries again).
    async fn publish_due(&self) {
        let Ok(last_acted) = self.db.proposals().last_acted() else {
            return;
        };
        if !pacing::may_publish(now(), last_acted, &Local) {
            return;
        }
        let proposals = self.db.proposals();
        let (Ok(comment), Ok(planned)) = (proposals.next_due(now()), proposals.next_planned(now()))
        else {
            return;
        };
        match earliest(comment, planned) {
            Some(Due::Comment(proposal)) => {
                if let Ok(()) | Err(NotSent::Failed(_)) = send(&self.db, &proposal).await {
                    (self.changed)();
                }
            }
            Some(Due::Plan(proposal, plan)) => self.make(&proposal, plan).await,
            None => {}
        }
    }

    // Makes a planned reaction or repost. Waits, as comments do, until Publora is set up. One
    // that cannot be made is dropped, leaving the post in review for the user, rather than tried
    // again every minute: unlike a comment, it has nothing of the user's to keep.
    async fn make(&self, proposal: &Proposal, plan: Plan) {
        let settings = self.db.settings();
        let (Ok(Some(_)), Ok(Some(_))) = (settings.publora_key(), settings.publora_platform())
        else {
            return;
        };
        let engagement = match plan {
            Plan::React { reaction } => Engagement::React(reaction),
            Plan::Repost => Engagement::Repost,
        };
        if engage(&self.db, proposal, engagement).await.is_err() {
            let _ = self.db.proposals().unplan(&proposal.id);
        }
        (self.changed)();
    }
}

/// The action the publisher takes next.
#[derive(Debug, PartialEq)]
enum Due {
    Comment(Proposal),
    Plan(Proposal, Plan),
}

/// Of the comment due earliest and the plan due earliest, the one due first; the comment when
/// both are due at the same time.
///
/// | comment due | plan due | next      |
/// | ----------- | -------- | --------- |
/// | 12:10       | 12:05    | the plan  |
/// | 12:10       | 12:10    | the comment |
/// | none        | 12:05    | the plan  |
/// | none        | none     | nothing   |
fn earliest(comment: Option<Proposal>, planned: Option<Proposal>) -> Option<Due> {
    let plan = planned.and_then(|proposal| {
        let planned = proposal.plan?;
        Some((proposal, planned))
    });
    match (comment, plan) {
        (Some(comment), Some((proposal, planned)))
            if planned.at < comment.scheduled_at.unwrap_or(i64::MAX) =>
        {
            Some(Due::Plan(proposal, planned.plan))
        }
        (Some(comment), _) => Some(Due::Comment(comment)),
        (None, Some((proposal, planned))) => Some(Due::Plan(proposal, planned.plan)),
        (None, None) => None,
    }
}

/// Why [`send`] did not publish a comment.
#[derive(Debug)]
pub enum NotSent {
    /// No Publora key or LinkedIn account is saved yet; the comment stays queued.
    NotSetUp,
    /// It is no longer queued, or another sender already holds it.
    Taken,
    /// It could not be published, and is marked failed with this reason, for the user to retry
    /// or decline.
    Failed(String),
    /// The database failed before anything was sent; the comment stays queued.
    Database(rusqlite::Error),
}

impl From<rusqlite::Error> for NotSent {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

/// Publishes one queued comment on LinkedIn now, whatever pacing says, and records the outcome:
/// published with its URN, or failed with the reason. The background publisher calls it for
/// the comment due next; "Post now" (AppState::approve_proposal) for the one just approved.
/// The comment is claimed first, so it is sent once even when both reach it at the same time.
pub async fn send(db: &Database, proposal: &Proposal) -> Result<(), NotSent> {
    let settings = db.settings();
    let (Some(key), Some(platform)) = (settings.publora_key()?, settings.publora_platform()?)
    else {
        return Err(NotSent::NotSetUp);
    };
    if !db.proposals().claim(&proposal.id, now())? {
        return Err(NotSent::Taken);
    }
    match comment(db, &Publora::new(key), &platform, proposal).await {
        Ok(urn) => {
            db.proposals().publish(&proposal.id, &urn, now())?;
            Ok(())
        }
        Err(reason) => {
            db.proposals().fail(&proposal.id, &reason)?;
            Err(NotSent::Failed(reason))
        }
    }
}

/// Reacting to, taking back a reaction to, or reposting the lead's post a proposal answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engagement {
    /// In place of any reaction given before.
    React(Reaction),
    Unreact,
    Repost,
}

/// Reacts to, unreacts to or reposts the post `proposal` answers, at once, and records it on the
/// proposal (a reaction or a repost settles a post still in review). Unlike a comment, nothing
/// is queued or marked failed: the reason it could not is returned, for the user to see and try
/// again.
pub async fn engage(
    db: &Database,
    proposal: &Proposal,
    engagement: Engagement,
) -> Result<(), String> {
    let database = |error: rusqlite::Error| format!("the database failed: {error}");
    let settings = db.settings();
    let (Some(key), Some(platform)) = (
        settings.publora_key().map_err(database)?,
        settings.publora_platform().map_err(database)?,
    ) else {
        return Err("set up publishing first: in Settings, save your Publora API key and choose the LinkedIn account".to_string());
    };
    let post = target(db, proposal)?.posted_id;
    let publora = Publora::new(key);
    match engagement {
        Engagement::React(reaction) => {
            publora
                .react(&platform, &post, reaction)
                .await
                .map_err(|error| error.to_string())?;
            db.proposals()
                .react(&proposal.id, reaction, now())
                .map_err(database)?;
        }
        Engagement::Unreact => {
            publora
                .unreact(&platform, &post)
                .await
                .map_err(|error| error.to_string())?;
            db.proposals().unreact(&proposal.id).map_err(database)?;
        }
        Engagement::Repost => {
            let urn = publora
                .repost(&platform, &post)
                .await
                .map_err(|error| error.to_string())?;
            db.proposals()
                .repost(&proposal.id, &urn, now())
                .map_err(database)?;
        }
    }
    Ok(())
}

// Where the activity `proposal` answers is on LinkedIn; or why that cannot be told, in words
// for the user.
fn target(db: &Database, proposal: &Proposal) -> Result<publora::Target, String> {
    let database = |error: rusqlite::Error| format!("the database failed: {error}");
    let activity = db
        .activities()
        .get(&proposal.activity_id)
        .map_err(database)?
        .ok_or("its activity is no longer collected")?;
    let raw = db
        .activities()
        .raw(&proposal.activity_id)
        .map_err(database)?
        .unwrap_or_default();
    // An item that is not JSON is read as empty: a comment's target is in its URL anyway.
    let raw = serde_json::from_str(&raw).unwrap_or_default();
    publora::target(activity.kind, &activity.url, &raw).ok_or_else(|| {
        "could not tell where it is on LinkedIn from what Apify collected".to_string()
    })
}

// Comments `proposal`'s text where its activity is on LinkedIn, and returns the comment's URN;
// or why it could not, in words for the user.
async fn comment(
    db: &Database,
    publora: &Publora,
    platform: &str,
    proposal: &Proposal,
) -> Result<String, String> {
    let target = target(db, proposal)?;
    let text = proposal
        .text
        .as_deref()
        .ok_or("it has no text to publish")?;
    publora
        .comment(platform, &target, text)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::{Kind, Planned, Status};

    // A post's proposal: queued for `scheduled_at` when given, else waiting with a like
    // planned for `planned_at`.
    fn proposal(id: &str, scheduled_at: Option<i64>, planned_at: Option<i64>) -> Proposal {
        Proposal {
            id: id.to_string(),
            activity_id: "a".to_string(),
            kind: Kind::Comment,
            status: if scheduled_at.is_some() {
                Status::Queued
            } else {
                Status::Proposed
            },
            choices: Vec::new(),
            text: None,
            scheduled_at,
            published_at: None,
            linkedin_urn: None,
            error: None,
            suggestion: None,
            reaction: None,
            reacted_at: None,
            reposted_at: None,
            plan: planned_at.map(|at| Planned {
                plan: Plan::React {
                    reaction: Reaction::Like,
                },
                at,
            }),
            created_at: 0,
            updated_at: 0,
        }
    }

    const LIKE: Plan = Plan::React {
        reaction: Reaction::Like,
    };

    #[test]
    fn takes_whichever_action_is_due_first() {
        let comment = || Some(proposal("c", Some(10), None));
        let planned = |at| Some(proposal("p", None, Some(at)));

        assert_eq!(
            earliest(comment(), planned(5)),
            Some(Due::Plan(proposal("p", None, Some(5)), LIKE))
        );
        // At the same time, the comment the user approved goes first.
        assert_eq!(
            earliest(comment(), planned(10)),
            Some(Due::Comment(proposal("c", Some(10), None)))
        );
        assert_eq!(
            earliest(None, planned(5)),
            Some(Due::Plan(proposal("p", None, Some(5)), LIKE))
        );
        assert_eq!(earliest(None, None), None);
    }
}
