//! Makes what the user approved on LinkedIn through Publora, in the background, for as long as
//! the app runs: each proposal's reaction, repost and comment, every one a part of its own in the
//! paced queue, and the reactions and reposts the user lets the app make on its own (Settings).
//! Once a minute, or when woken (a proposal approved or retried, the Publora settings saved), it
//! makes the part due earliest, if src/pacing.rs allows one now: in working hours, and a gap
//! after the last, and its lead has not had the most proposals a day the user allows go out
//! today (Settings; the rest move to a later day, models::proposals' `hold_back`). "Post now"
//! skips all of that: it sends every part of its proposal at once through [`send`], the same way
//! the publisher does.
//!
//! One part per check, at most: the gap keeps the next one at least 10 minutes away anyway. An
//! approved part that cannot be made marks its proposal failed with the reason, for the user to
//! retry or decline, rather than tried again every minute. Until a Publora key and a LinkedIn
//! connection are saved, or while the user has turned scheduling off (Settings), everything
//! simply waits in the queue.

use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tokio::sync::Notify;
use tokio::time::{MissedTickBehavior, interval};

use crate::db::{Database, now};
use crate::models::engagements::Content;
use crate::models::proposals::{Part, Proposal, Reaction, Status};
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

    // Makes the part due earliest, of any proposal, if one is due and pacing allows it now: a
    // comment, reaction or repost the user approved, or a reaction or repost planned on their
    // settings. Every kind keeps the same gap after the last action of any kind. Does nothing
    // until Publora is set up, while scheduling is off (Settings), or when the database fails
    // (the next check tries again).
    async fn publish_due(&self) {
        if !matches!(self.db.settings().scheduling(), Ok(true)) {
            return;
        }
        let Ok(last_acted) = self.db.proposals().last_acted() else {
            return;
        };
        if !pacing::may_publish(now(), last_acted, &Local) {
            return;
        }
        // First, a lead at the most a day (Settings) has the rest of theirs moved to a later day,
        // so what is next below is a part that may go out today.
        if let Ok(Some(limit)) = self.db.settings().daily_limit() {
            let today = pacing::day_of(now(), &Local);
            if let Ok(held) = self.db.proposals().hold_back(now(), limit, today)
                && held > 0
            {
                (self.changed)();
            }
        }
        let Ok(Some((proposal, part))) = self.db.proposals().next_due(now()) else {
            return;
        };
        if let Ok(()) | Err(NotSent::Failed(_)) = send(&self.db, &proposal, part).await {
            (self.changed)();
        }
    }
}

/// Why [`send`] did not make a part.
#[derive(Debug)]
pub enum NotSent {
    /// No Publora key or LinkedIn account is saved yet; the part stays due.
    NotSetUp,
    /// It is neither approved nor in review any more, or another sender already holds it.
    Taken,
    /// It could not be made, for this reason. An approved proposal is marked failed with it, for
    /// the user to retry or decline; one still in review only drops the part the app planned
    /// on its own, which the user can still approve.
    Failed(String),
    /// The database failed; the part stays due, unless it was already made.
    Database(rusqlite::Error),
}

impl From<rusqlite::Error> for NotSent {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

/// Makes one part of a proposal on LinkedIn now, whatever pacing says, and records the outcome:
/// made (the proposal published once nothing is left), or not, with the reason ([`NotSent`]).
/// The background publisher calls it for the part due next; "Post now" (AppState) for each
/// part of the proposal it sends. The part's schedule is claimed first (models::schedules), so
/// a part is sent once even when both reach it at the same time, and what it sends is what the
/// schedule holds.
pub async fn send(db: &Database, proposal: &Proposal, part: Part) -> Result<(), NotSent> {
    let settings = db.settings();
    let (Some(key), Some(platform)) = (settings.publora_key()?, settings.publora_platform()?)
    else {
        return Err(NotSent::NotSetUp);
    };
    let Some(schedule) = db.schedules().claim(&proposal.id, part)? else {
        return Err(NotSent::Taken);
    };
    let publora = Publora::new(key);
    match make(db, &publora, &platform, proposal, &schedule.content).await {
        Ok(urn) => {
            db.proposals().sent(&schedule, urn.as_deref(), now())?;
        }
        Err(reason) => {
            // A proposal in review only loses the part the app planned on its own, which the
            // user can still approve; an approved one fails, for them to retry or decline.
            db.schedules().fail(&schedule.id, &reason)?;
            if proposal.status != Status::Proposed {
                db.proposals().fail(&proposal.id, &reason)?;
            }
            return Err(NotSent::Failed(reason));
        }
    };
    Ok(())
}

// Makes `content` (what a schedule of `proposal` holds) through Publora: its reaction, its
// repost, or its comment. Returns what it made as its URN on LinkedIn (none for a reaction), or
// why it could not, in words for the user.
async fn make(
    db: &Database,
    publora: &Publora,
    platform: &str,
    proposal: &Proposal,
    content: &Content,
) -> Result<Option<String>, String> {
    match content {
        Content::Reaction { reaction } => {
            let post = target(db, proposal)?.posted_id;
            publora
                .react(platform, &post, *reaction)
                .await
                .map_err(|error| error.to_string())?;
            Ok(None)
        }
        Content::Repost => {
            let post = target(db, proposal)?.posted_id;
            let urn = publora
                .repost(platform, &post)
                .await
                .map_err(|error| error.to_string())?;
            Ok(Some(urn))
        }
        Content::Comment { text } => comment(db, publora, platform, proposal, text)
            .await
            .map(Some),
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
/// proposal: for a post already settled (published or declined), which has no approval left to
/// schedule it. A post in review or queued goes through the queue instead (AppState refuses it
/// here). Nothing is marked failed: the reason it could not is returned, for the user to see and
/// try again.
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

// Comments `text` where `proposal`'s activity is on LinkedIn, and returns the comment's URN; or
// why it could not, in words for the user.
async fn comment(
    db: &Database,
    publora: &Publora,
    platform: &str,
    proposal: &Proposal,
    text: &str,
) -> Result<String, String> {
    let target = target(db, proposal)?;
    publora
        .comment(platform, &target, text)
        .await
        .map_err(|error| error.to_string())
}
