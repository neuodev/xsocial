//! Actions on many activities, schedules or proposals at once, for the agent, so "schedule all
//! my low ones" or "cancel everything in the queue" is one tool call rather than a call per item,
//! which a chat's answer has no time for (agent.rs, `TIMEOUT`). Each takes what it acts on by id,
//! or by what the user named ([`Activities`], [`Schedules`], [`Proposals`]), acts on each in turn
//! through the same routes the window's single actions use, and says what it did and what it
//! passed over, and why ([`Bulk`]). The actions live once, here, on `AppState`; the MCP tools
//! (mcp.rs, `schedule_activities`, `settle_activities`, `snooze_activities`, `cancel_schedules`,
//! `retry_schedules`, `cancel_proposals`) are thin wrappers over them.
//!
//! Settling, snoozing and cancelling are one request to the API, which acts on them all in one
//! statement, however many, and answer a count ([`Many`]). Scheduling and retrying act on each
//! item in turn, each taking its slot of the paced queue: one call takes at most [`AT_ONCE`];
//! past it, [`Bulk::remaining`] says how many more there are, for another call to take. Taken
//! from the review, an activity already scheduled is no longer among them, so the next call
//! goes on where the last one stopped.
//!
//! ```text
//! schedule_activities { "activities": { "from": "review", "importance": "low" } }
//!   → { "done": ["a1", "a2"], "skipped": [{ "id": "a3", "reason": "…" }], "remaining": 0 }
//! ```

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{ActivityCard, AppState, Engage, Error, Topic};
use crate::models::activities::{Importance, Shelf};
use crate::models::proposals::{Proposal, Status as ProposalStatus};
use crate::models::schedules::{Schedule, Status as ScheduleStatus};
use crate::remote::Remote;
use crate::remote::review::ActivitySelection;

/// The most items one bulk call acts on. Scheduling one asks the API twice at most (to schedule
/// it, then to settle it), about half a second each: 100 take under two minutes, well within
/// a chat answer's five.
pub const AT_ONCE: usize = 100;

/// A page of the review or the schedules read while gathering what to act on: the most the API
/// gives at once.
const PAGE: u32 = 100;

/// Which activities a bulk action takes. In JSON:
///
/// ```json
/// { "from": "ids", "activityIds": ["a1", "a2"] }
/// { "from": "review", "importance": "low" }
/// { "from": "review", "importance": null }
/// ```
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    tag = "from",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Activities {
    /// These activities, by their ids from review or get_activity, in this order.
    Ids { activity_ids: Vec<String> },
    /// Those waiting for the user's review, in its order (the most important first): only those
    /// of one importance ("high", "medium" with those not ranked yet, or "low"), or all of them
    /// with null.
    Review { importance: Option<Importance> },
}

/// Which of the user's schedules a bulk action takes. In JSON:
///
/// ```json
/// { "from": "ids", "scheduleIds": ["s1", "s2"] }
/// { "from": "all" }
/// ```
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    tag = "from",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Schedules {
    /// These schedules, by their ids from list_schedules or review, in this order.
    Ids { schedule_ids: Vec<String> },
    /// Every one the action applies to: those waiting in the queue to cancel, those that failed
    /// (and are not waiting again) to retry.
    All,
}

/// Which of the user's proposals a bulk action takes. In JSON:
///
/// ```json
/// { "from": "ids", "proposalIds": ["p1", "p2"] }
/// { "from": "all" }
/// ```
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    tag = "from",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Proposals {
    /// These proposals, by their ids from list_proposals or review, in this order.
    Ids { proposal_ids: Vec<String> },
    /// Every one waiting to be written or being written.
    All,
}

/// What a bulk action did: the ids it acted on, in order; those it passed over, with why; and
/// how many more it would have taken past [`AT_ONCE`], for another call (0 when it took all).
#[derive(Debug, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Bulk {
    pub done: Vec<String>,
    pub skipped: Vec<Skipped>,
    pub remaining: usize,
}

/// An item a bulk action passed over, and why, in words for the user: "All of it is scheduled
/// already."
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub struct Skipped {
    pub id: String,
    pub reason: String,
}

/// What an action the API does on many at once, in one statement (settling, snoozing,
/// cancelling), did: how many it acted on, and, of those named by id, those it passed over,
/// with why. A count rather than the ids, as "settle all" may take thousands, too many for a
/// chat's answer to hold.
///
/// ```json
/// { "done": 2357, "skipped": [] }
/// ```
#[derive(Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct Many {
    pub done: usize,
    pub skipped: Vec<Skipped>,
}

/// Why an activity named by id was not settled or snoozed.
const NOT_UNSETTLED: &str =
    "It is not one of your unsettled activities: unknown, another member's, or settled already.";

/// Why an activity named by id was not archived.
const NOT_IN_REVIEW: &str = "It is not one of your activities in review: unknown, another \
                             member's, settled, deleted or archived already.";

/// Why a schedule named by id was not cancelled.
const NOT_WAITING: &str =
    "It is not one of your schedules still waiting: unknown, being sent, or finished already.";

/// Why a proposal named by id was not cancelled.
const NOT_WRITING: &str = "It is not one of your proposals waiting to be written: unknown, \
                           written, failed, or cancelled already.";

impl Activities {
    /// These activities as the API's bulk routes select them.
    fn selection(&self) -> ActivitySelection<'_> {
        match self {
            Activities::Ids { activity_ids } => ActivitySelection::Ids(activity_ids),
            Activities::Review { importance } => ActivitySelection::Waiting(*importance),
        }
    }

    /// The ids named, `None` when taken from the review.
    fn named(&self) -> Option<&[String]> {
        match self {
            Activities::Ids { activity_ids } => Some(activity_ids),
            Activities::Review { .. } => None,
        }
    }
}

impl Schedules {
    /// The ids named, `None` for all of them.
    fn named(&self) -> Option<&[String]> {
        match self {
            Schedules::Ids { schedule_ids } => Some(schedule_ids),
            Schedules::All => None,
        }
    }
}

impl Proposals {
    /// The ids named, `None` for all of them.
    fn named(&self) -> Option<&[String]> {
        match self {
            Proposals::Ids { proposal_ids } => Some(proposal_ids),
            Proposals::All => None,
        }
    }
}

impl Bulk {
    /// Records the outcome of acting on `id`: done, or skipped with the error's words.
    fn record(&mut self, id: String, outcome: Result<(), Error>) {
        match outcome {
            Ok(()) => self.done.push(id),
            Err(error) => self.skip(id, error.to_string()),
        }
    }

    fn skip(&mut self, id: String, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            id,
            reason: reason.into(),
        });
    }
}

impl AppState {
    /// Schedules each of `activities` (as `schedule_engagement` does one, paced in the queue):
    /// `engage` for all of them, or, with `None`, what Claude suggested for each
    /// ([`Engage::suggested`]); and settles each one scheduled when `settle` says, taking it
    /// out of the review. One Claude has proposed nothing for, or the API refuses (scheduling
    /// off, a reaction on a lead's comment, all of it scheduled already), is skipped with why.
    /// Taken from the review, those with something scheduled or sent already are left out.
    pub async fn schedule_activities(
        &self,
        activities: &Activities,
        engage: Option<&Engage>,
        settle: bool,
    ) -> Result<Bulk, Error> {
        let remote = self.account.remote()?;
        let (cards, mut bulk) = gather(&remote, activities, |card| {
            !engaged_or_waiting(&card.schedules)
        })
        .await?;
        for card in cards {
            let id = card.activity.id.clone();
            // What to send: the one engagement given, or what Claude suggested for this one.
            let chosen = match engage {
                Some(engage) => engage.clone(),
                None => match suggested(card.proposal.as_ref()) {
                    Ok(chosen) => chosen,
                    Err(reason) => {
                        bulk.skip(id, reason);
                        continue;
                    }
                },
            };
            // Scheduled, then settled if asked; a settle refused after a schedule made still
            // counts the activity as done, as what it sends is queued.
            let scheduled = remote.schedule(&id, &chosen, false).await;
            if scheduled.is_ok() && settle {
                let _ = remote.settle(&id).await;
            }
            bulk.record(id, scheduled);
        }
        (self.notify)(&[Topic::Schedules, Topic::Activities]);
        Ok(bulk)
    }

    /// Settles every one of `activities`: the user engaged with it, or chose not to, and it
    /// leaves their review. What is still scheduled for it goes out all the same. The API
    /// settles them in one statement, however many (`Remote::settle_many`).
    pub async fn settle_activities(&self, activities: &Activities) -> Result<Many, Error> {
        let remote = self.account.remote()?;
        let settled = remote.settle_many(activities.selection()).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(outcome(activities.named(), &settled, NOT_UNSETTLED))
    }

    /// Snoozes every one of `activities` out of the review until tomorrow, as `snooze_activity`
    /// does one, in one statement however many (`Remote::snooze_many`).
    pub async fn snooze_activities(&self, activities: &Activities) -> Result<Many, Error> {
        let until = super::tomorrow()?;
        let remote = self.account.remote()?;
        let snoozed = remote.snooze_many(activities.selection(), until).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(outcome(activities.named(), &snoozed, NOT_UNSETTLED))
    }

    /// Archives every one of `activities` out of the review, onto the Archived shelf until
    /// unarchived or deleted, as `archive_activity` does one, in one statement however many
    /// (`Remote::archive_many`).
    pub async fn archive_activities(&self, activities: &Activities) -> Result<Many, Error> {
        let remote = self.account.remote()?;
        let archived = remote.archive_many(activities.selection()).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(outcome(activities.named(), &archived, NOT_IN_REVIEW))
    }

    /// Cancels every one of `schedules` still waiting: none of them goes out. `All` takes every
    /// one in the queue (scheduled, not yet being sent). In one statement however many
    /// (`Remote::cancel_many`).
    pub async fn cancel_schedules(&self, schedules: &Schedules) -> Result<Many, Error> {
        let remote = self.account.remote()?;
        let cancelled = remote.cancel_many(schedules.named()).await?;
        (self.notify)(&[Topic::Schedules]);
        Ok(outcome(schedules.named(), &cancelled, NOT_WAITING))
    }

    /// Cancels every one of `proposals` waiting to be written or being written: none of them is
    /// written, unless retried, and this desktop's writer stops the one under way. `All` takes
    /// every one of the user's. In one statement however many (`Remote::cancel_proposals`).
    pub async fn cancel_proposals(&self, proposals: &Proposals) -> Result<Many, Error> {
        let remote = self.account.remote()?;
        let cancelled = remote.cancel_proposals(proposals.named()).await?;
        (self.wake.stop_writing)(&cancelled);
        (self.notify)(&[Topic::Proposals]);
        Ok(outcome(proposals.named(), &cancelled, NOT_WRITING))
    }

    /// Sends each of `schedules` that failed again, due now, paced as everything is. `All`
    /// takes the latest failure of each part not waiting to go out again already
    /// ([`to_retry`]).
    pub async fn retry_schedules(&self, schedules: &Schedules) -> Result<Bulk, Error> {
        let remote = self.account.remote()?;
        let ids = match schedules {
            Schedules::Ids { schedule_ids } => schedule_ids.clone(),
            Schedules::All => {
                // The failed and those waiting to go out, read at once.
                let (failed, mut open, sending) = tokio::try_join!(
                    all_in(&remote, ScheduleStatus::Failed),
                    all_in(&remote, ScheduleStatus::Scheduled),
                    all_in(&remote, ScheduleStatus::Sending),
                )?;
                open.extend(sending);
                ids_of(&to_retry(failed, &open))
            }
        };
        let mut bulk = Bulk::default();
        // One after another: each takes the next free slot of the paced queue, in order.
        for id in capped(ids, &mut bulk) {
            let retried = remote.retry_schedule(&id).await;
            bulk.record(id, retried);
        }
        (self.notify)(&[Topic::Schedules]);
        Ok(bulk)
    }
}

/// The cards of the activities `activities` names, up to [`AT_ONCE`] (the rest counted in the
/// [`Bulk`] it starts, as `remaining`): named by id, each as it is, an id the org has none of
/// skipped; taken from the review, only those `keep` says, so one already acted on is not
/// taken again.
async fn gather(
    remote: &Remote,
    activities: &Activities,
    keep: impl Fn(&ActivityCard) -> bool,
) -> Result<(Vec<ActivityCard>, Bulk), Error> {
    let mut bulk = Bulk::default();
    match activities {
        Activities::Ids { activity_ids } => {
            // Each id once, in the order given; those past the limit only counted.
            let mut seen = BTreeSet::new();
            let ids: Vec<String> = activity_ids
                .iter()
                .filter(|id| seen.insert(id.as_str()))
                .cloned()
                .collect();
            let ids = capped(ids, &mut bulk);
            let cards = remote.cards(&ids).await?;
            // An id with no card is no activity of the org's.
            for id in &ids {
                if !cards.iter().any(|card| &card.activity.id == id) {
                    bulk.skip(id.clone(), "there is no activity with this id");
                }
            }
            Ok((cards, bulk))
        }
        Activities::Review { importance } => {
            let cards: Vec<ActivityCard> = review(remote, *importance)
                .await?
                .into_iter()
                .filter(|card| keep(card))
                .collect();
            let cards = capped(cards, &mut bulk);
            Ok((cards, bulk))
        }
    }
}

/// Every card waiting for the user's review, at `importance` (all with `None`), in its order,
/// a page after another.
async fn review(
    remote: &Remote,
    importance: Option<Importance>,
) -> Result<Vec<ActivityCard>, Error> {
    let mut cards = Vec::new();
    let mut from: Option<String> = None;
    loop {
        let page = remote
            .review(Shelf::Waiting, importance, from.as_deref(), PAGE)
            .await?;
        cards.extend(page.activities);
        match page.next {
            Some(next) => from = Some(next),
            None => return Ok(cards),
        }
    }
}

/// Every one of the user's schedules in `status`, a page after another.
async fn all_in(remote: &Remote, status: ScheduleStatus) -> Result<Vec<Schedule>, Error> {
    let mut schedules = Vec::new();
    let mut from: Option<String> = None;
    loop {
        let page = remote.schedules(&[status], from.as_deref(), PAGE).await?;
        schedules.extend(page.schedules);
        match page.next {
            Some(next) => from = Some(next),
            None => return Ok(schedules),
        }
    }
}

fn ids_of(schedules: &[Schedule]) -> Vec<String> {
    schedules
        .iter()
        .map(|schedule| schedule.id.clone())
        .collect()
}

/// How acting at once went, given the ids the API answered `done`: taken by what the user named
/// (`asked` `None`), only how many; named by id, also those passed over, with `reason`
/// ([`passed_over`]).
fn outcome(asked: Option<&[String]>, done: &[String], reason: &str) -> Many {
    match asked {
        None => Many {
            done: done.len(),
            skipped: Vec::new(),
        },
        Some(asked) => passed_over(asked, done, reason),
    }
}

/// How acting at once on the ids `asked` went, given those the API answered `done`: each id
/// asked counted once, those not done skipped with `reason`, in the order asked.
///
/// | asked            | done   | answer                         |
/// | ---------------- | ------ | ------------------------------ |
/// | a1, a2, a1, nope | a1, a2 | done: 2, skipped: nope (why)   |
/// | a1               | none   | done: 0, skipped: a1 (why)     |
fn passed_over(asked: &[String], done: &[String], reason: &str) -> Many {
    let done: BTreeSet<&str> = done.iter().map(String::as_str).collect();
    let mut seen = BTreeSet::new();
    let mut many = Many::default();
    for id in asked.iter().filter(|id| seen.insert(id.as_str())) {
        if done.contains(id.as_str()) {
            many.done += 1;
        } else {
            many.skipped.push(Skipped {
                id: id.clone(),
                reason: reason.to_string(),
            });
        }
    }
    many
}

/// The first [`AT_ONCE`] of `items`, counting the rest in `bulk` as remaining: 130 items → the
/// first 100, and 30 remaining.
fn capped<T>(mut items: Vec<T>, bulk: &mut Bulk) -> Vec<T> {
    bulk.remaining = items.len().saturating_sub(AT_ONCE);
    items.truncate(AT_ONCE);
    items
}

/// What Claude suggested for an activity, as an engagement to send ([`Engage::suggested`]); or
/// why there is none, while Claude has written nothing for it.
fn suggested(proposal: Option<&Proposal>) -> Result<Engage, &'static str> {
    let proposal = proposal
        .filter(|proposal| proposal.status == ProposalStatus::Written)
        .ok_or("Claude has proposed nothing for it yet")?;
    let pick = proposal.choices.iter().find(|choice| choice.pick);
    Ok(Engage::suggested(
        proposal.kind,
        proposal.suggestion.as_ref(),
        pick.map(|choice| choice.text.as_str()),
    ))
}

/// Whether something of an activity was scheduled and is waiting, being sent or sent: then the
/// review's bulk scheduling leaves it, as the user (or a call before) already chose for it. A
/// schedule that failed or was cancelled does not count.
fn engaged_or_waiting(schedules: &[Schedule]) -> bool {
    schedules.iter().any(|schedule| {
        matches!(
            schedule.status,
            ScheduleStatus::Scheduled | ScheduleStatus::Sending | ScheduleStatus::Done
        )
    })
}

/// The failures worth retrying among `failed` (the latest first, as list_schedules gives
/// them), given what is `open` (scheduled or being sent): the latest failure of each part of a
/// proposal (its reaction, repost or comment), unless that part is waiting to go out again.
///
/// | failed                                   | open        | retried         |
/// | ---------------------------------------- | ----------- | --------------- |
/// | s2 (p1's comment), s1 (p1's comment)     | none        | s2, the latest  |
/// | s3 (p2's like)                           | p2's like   | none            |
/// | s4 (p3's like), s5 (p3's repost)         | none        | s4, s5          |
fn to_retry(failed: Vec<Schedule>, open: &[Schedule]) -> Vec<Schedule> {
    // A part of a proposal, by its proposal's id and the part's text: ("p1", "comment").
    let part = |schedule: &Schedule| {
        (
            schedule.proposal_id.clone(),
            schedule.content.part().as_str(),
        )
    };
    // The parts waiting already, then each part as its latest failure takes it: a later
    // (older) failure of the same part finds it taken.
    let mut taken: BTreeSet<_> = open.iter().map(part).collect();
    failed
        .into_iter()
        .filter(|schedule| taken.insert(part(schedule)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::engagements::{Content, Reaction};
    use crate::models::proposals::proposal::Choice;
    use crate::models::proposals::{Action, Kind, Suggestion};

    // A schedule `id` of proposal `proposal`, sending `content`, in `status`.
    fn schedule(id: &str, proposal: &str, content: Content, status: ScheduleStatus) -> Schedule {
        Schedule {
            id: id.to_string(),
            proposal_id: proposal.to_string(),
            content,
            due_at: 0,
            status,
            engagement_id: None,
            error: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn like() -> Content {
        Content::Reaction {
            reaction: Reaction::Like,
        }
    }

    fn comment() -> Content {
        Content::Comment {
            text: "Agreed.".to_string(),
        }
    }

    // A post's proposal in `status`, suggesting a like and a comment, its pick "Agreed.".
    fn proposal(status: ProposalStatus) -> Proposal {
        let choice = |position: i64, text: &str, pick| Choice {
            id: format!("c{position}"),
            position,
            text: text.to_string(),
            reason: "Because.".to_string(),
            pick,
        };
        Proposal {
            id: "p1".to_string(),
            activity_id: "a1".to_string(),
            kind: Kind::Comment,
            status,
            choices: vec![
                choice(1, "Nice.", false),
                choice(2, "Agreed.", true),
                choice(3, "Well put.", false),
            ],
            suggestion: Some(Suggestion {
                reaction: Reaction::Like,
                action: Action::Comment,
                reason: "Because.".to_string(),
            }),
            error: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn sends_what_claude_suggested_once_it_is_written() {
        assert_eq!(
            suggested(Some(&proposal(ProposalStatus::Written))),
            Ok(Engage {
                reaction: Some(Reaction::Like),
                repost: false,
                comment: Some("Agreed.".to_string()),
            })
        );
        assert!(suggested(Some(&proposal(ProposalStatus::Writing))).is_err());
        assert!(suggested(None).is_err());
    }

    #[test]
    fn leaves_what_waits_or_went_out_but_not_what_failed() {
        let with = |status| [schedule("s1", "p1", like(), status)];

        assert!(engaged_or_waiting(&with(ScheduleStatus::Scheduled)));
        assert!(engaged_or_waiting(&with(ScheduleStatus::Sending)));
        assert!(engaged_or_waiting(&with(ScheduleStatus::Done)));
        assert!(!engaged_or_waiting(&with(ScheduleStatus::Failed)));
        assert!(!engaged_or_waiting(&with(ScheduleStatus::Cancelled)));
        assert!(!engaged_or_waiting(&[]));
    }

    #[test]
    fn retries_the_latest_failure_of_each_part_not_waiting_again() {
        let failed = vec![
            schedule("s2", "p1", comment(), ScheduleStatus::Failed),
            schedule("s1", "p1", comment(), ScheduleStatus::Failed),
            schedule("s3", "p2", like(), ScheduleStatus::Failed),
            schedule("s4", "p3", like(), ScheduleStatus::Failed),
            schedule("s5", "p3", Content::Repost, ScheduleStatus::Failed),
        ];
        let open = [schedule("s6", "p2", like(), ScheduleStatus::Scheduled)];

        assert_eq!(ids_of(&to_retry(failed, &open)), ["s2", "s4", "s5"]);
    }

    #[test]
    fn reads_what_to_act_on_as_the_agent_writes_it() {
        let read = |json| serde_json::from_value::<Activities>(json);

        assert!(matches!(
            read(serde_json::json!({ "from": "review", "importance": "low" })),
            Ok(Activities::Review {
                importance: Some(Importance::Low)
            })
        ));
        assert!(matches!(
            read(serde_json::json!({ "from": "review", "importance": null })),
            Ok(Activities::Review { importance: None })
        ));
        assert!(matches!(
            read(serde_json::json!({ "from": "ids", "activityIds": ["a1"] })),
            Ok(Activities::Ids { activity_ids }) if activity_ids == ["a1"]
        ));
        assert!(read(serde_json::json!({ "from": "everything" })).is_err());
        assert!(matches!(
            serde_json::from_value::<Schedules>(serde_json::json!({ "from": "all" })),
            Ok(Schedules::All)
        ));
        assert!(matches!(
            serde_json::from_value::<Proposals>(
                serde_json::json!({ "from": "ids", "proposalIds": ["p1"] })
            ),
            Ok(Proposals::Ids { proposal_ids }) if proposal_ids == ["p1"]
        ));
    }

    // Through the API on its real build, with two replies being written: one cancelled by id,
    // an unknown id skipped with why, then the other with all of them; none left to cancel or
    // to write, until the first, retried, waits again.
    #[tokio::test]
    async fn cancels_proposals_not_written_yet() {
        let (app, ids) = crate::state::tests::cloud_being_written().await;
        let remote = app.account.remote().unwrap();
        let first = ids[0].clone();
        let unknown = "00000000-0000-4000-8000-000000000000".to_string();

        let by_id = app
            .cancel_proposals(&Proposals::Ids {
                proposal_ids: vec![first.clone(), unknown.clone()],
            })
            .await
            .unwrap();
        let rest = app.cancel_proposals(&Proposals::All).await.unwrap();

        assert_eq!(
            by_id,
            Many {
                done: 1,
                skipped: vec![Skipped {
                    id: unknown,
                    reason: NOT_WRITING.to_string()
                }]
            }
        );
        assert_eq!(
            rest,
            Many {
                done: 1,
                skipped: Vec::new()
            }
        );
        assert_eq!(
            app.cancel_proposals(&Proposals::All).await.unwrap(),
            Many::default()
        );
        assert!(remote.lease_proposal().await.unwrap().is_none());
        assert!(app.retry_proposal(&first).await.unwrap());
        let leased = remote.lease_proposal().await.unwrap().unwrap();
        assert_eq!(leased.proposal.id, first);
    }

    // Through the API on its real build, with two replies waiting for review, each with its pick
    // "Well said.": both scheduled in one call as suggested, and a second call finds none left
    // to take; the queue cancelled in one request, counted, then none left; nothing failed to
    // retry; both snoozed by importance, then settled by id; an id the org has none of skipped
    // with why, snoozed or settled.
    #[tokio::test]
    async fn schedules_cancels_and_settles_the_review_at_once() {
        let (app, _) = crate::state::tests::cloud_with_proposals().await;
        let review = Activities::Review { importance: None };

        let scheduled = app.schedule_activities(&review, None, false).await.unwrap();
        let again = app.schedule_activities(&review, None, false).await.unwrap();
        let queue = app
            .schedules(&[ScheduleStatus::Scheduled], None, 30)
            .await
            .unwrap();

        assert_eq!(scheduled.done.len(), 2, "{scheduled:?}");
        assert!(scheduled.skipped.is_empty(), "{scheduled:?}");
        assert_eq!(again, Bulk::default());
        let said = Content::Comment {
            text: "Well said.".to_string(),
        };
        assert_eq!(queue.schedules.len(), 2);
        assert!(
            queue
                .schedules
                .iter()
                .all(|card| card.schedule.content == said)
        );

        let cancelled = app.cancel_schedules(&Schedules::All).await.unwrap();
        assert_eq!(
            cancelled,
            Many {
                done: 2,
                skipped: Vec::new()
            }
        );
        assert_eq!(
            app.cancel_schedules(&Schedules::All).await.unwrap(),
            Many::default()
        );
        assert_eq!(
            app.retry_schedules(&Schedules::All).await.unwrap(),
            Bulk::default()
        );

        // Both snoozed by importance, then settled by id, off the snoozed shelf.
        let medium = Activities::Review {
            importance: Some(Importance::Medium),
        };
        let snoozed = app.snooze_activities(&medium).await.unwrap();
        assert_eq!(snoozed.done, 2, "{snoozed:?}");
        let shelf = app.review(Shelf::Snoozed, None, None, 20).await.unwrap();
        let ids = shelf
            .activities
            .iter()
            .map(|card| card.activity.id.clone())
            .collect();
        let settled = app
            .settle_activities(&Activities::Ids { activity_ids: ids })
            .await
            .unwrap();
        assert_eq!(
            settled,
            Many {
                done: 2,
                skipped: Vec::new()
            }
        );
        for shelf in [Shelf::Waiting, Shelf::Snoozed] {
            let left = app.review(shelf, None, None, 20).await.unwrap();
            assert!(left.activities.is_empty(), "{shelf:?}");
        }

        let unknown = "00000000-0000-4000-8000-000000000000".to_string();
        let snoozed = app
            .snooze_activities(&Activities::Ids {
                activity_ids: vec![unknown.clone()],
            })
            .await
            .unwrap();
        assert_eq!(snoozed.skipped.len(), 1, "{snoozed:?}");
        assert_eq!(snoozed.skipped[0].id, unknown);
        let unsettled = app
            .settle_activities(&Activities::Ids {
                activity_ids: vec![unknown.clone()],
            })
            .await
            .unwrap();
        assert_eq!(unsettled.done, 0, "{unsettled:?}");
        assert_eq!(unsettled.skipped[0].id, unknown);
    }

    #[test]
    fn counts_each_id_once_and_skips_those_not_done() {
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();

        let many = passed_over(
            &ids(&["a1", "a2", "a1", "nope"]),
            &ids(&["a2", "a1"]),
            "why",
        );

        assert_eq!(many.done, 2);
        assert_eq!(
            many.skipped,
            [Skipped {
                id: "nope".to_string(),
                reason: "why".to_string()
            }]
        );
        assert_eq!(passed_over(&ids(&["a1"]), &[], "why").skipped.len(), 1);
    }

    #[test]
    fn takes_at_most_a_hundred_at_once() {
        let mut bulk = Bulk::default();

        assert_eq!(capped((0..130).collect(), &mut bulk).len(), 100);
        assert_eq!(bulk.remaining, 30);
        assert_eq!(capped(vec![1, 2], &mut bulk), [1, 2]);
        assert_eq!(bulk.remaining, 0);
    }
}
