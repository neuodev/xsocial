//! Engagement proposals: for one new post or comment of a lead, what Claude proposes doing with
//! it, what the user changes and approves, and what becomes of it, from being written to being
//! out on LinkedIn. The table holds only the proposal and the user's review of it
//! (migrations/0038_scheduled.sql); what approving it schedules is in `schedules`
//! (models::schedules) and what was done on LinkedIn in `engagements` (models::engagements),
//! which a proposal reads back through the view `proposals_engaged_view` as its fields below.
//!
//! # What a proposal does
//!
//! A proposal for a lead's post (`Kind::Comment`) does up to three things on LinkedIn, each a
//! [`Part`] of its own, scheduled and made on its own:
//!
//! | part     | will do                           | due (a schedule)   | done (an engagement)  |
//! | -------- | --------------------------------- | ------------------ | --------------------- |
//! | reaction | `planned_reaction` (every post)   | `reaction_due_at`  | `reaction`, `reacted_at` |
//! | repost   | `planned_repost`                  | `repost_due_at`    | `reposted_at`         |
//! | comment  | its `choices`, then `text`        | `scheduled_at`     | `published_at`        |
//!
//! Each part is made either by the app through Publora, when its schedule is due, or by the user
//! by hand on LinkedIn, which the app records ([`ByHand`]); `reacted_by`, `reposted_by` and
//! `commented_by` say which ([`Maker`]). With scheduling off (Settings) only the user makes them.
//!
//! A proposal for a lead's comment (`Kind::Reply`) only has the comment part: the reply.
//!
//! What it will do starts as Claude's [`Suggestion`] (a reaction, then a repost, a comment or
//! nothing more), which the user changes in review. The suggestion itself is kept as Claude made
//! it, so what Claude proposed and what the user sent can be compared.
//!
//! # Its life
//!
//! ```text
//!   writing ──> proposed ──> queued ──> published
//!      │            │           │
//!      └─> failed   └─> declined └─> failed
//! ```
//!
//! - `writing`: Claude is writing it (write.rs).
//! - `proposed`: in review, for the user to change, approve or decline (review.rs). The app may
//!   already make its reaction and repost on its own, when the user turned that on in Settings.
//! - `queued`: approved; each part waits for its turn in the paced queue (queue.rs).
//! - `published`: every part it will do is done, including, for a post with no comment, when
//!   the app made its reaction and repost on its own while it was in review.
//! - `declined`: turned down; nothing more is made for it.
//! - `failed`: writing it, or making an approved part, failed; `error` says why, and retrying
//!   goes back a step.
//!
//! # Where things are
//!
//! - kinds.rs: the enums ([`Kind`], [`Status`], [`Reaction`], [`Action`], [`Part`]).
//! - suggestion.rs: what Claude suggests ([`Suggestion`]).
//! - proposal.rs: a proposal as read ([`Proposal`], [`Choice`]) and what is written into one
//!   ([`Written`], [`Approval`]).
//! - read.rs: reading proposals.
//! - write.rs: what the writer does (src/engagement.rs): opening, suggesting, proposing,
//!   revising, failing and retrying.
//! - review.rs: what the user does in review: changing what it will do, approving, declining,
//!   taking it back out of the queue.
//! - queue.rs: what the publisher does (src/publisher.rs): what is due next, claiming, recording
//!   what was made, and publishing a proposal once nothing is left.
//! - hand.rs: what the user made by hand on LinkedIn, as the Chrome extension saw it or the user
//!   said ([`ByHand`]).

mod hand;
mod kinds;
mod proposal;
mod queue;
mod read;
mod review;
mod suggestion;
mod write;

#[cfg(test)]
pub(crate) mod fixtures;

pub use hand::ByHand;
pub use kinds::{Action, Kind, Maker, Part, Reaction, Status};
pub use proposal::{Approval, Choice, Proposal, Written};
pub use suggestion::Suggestion;

use crate::db::Database;

/// The proposals table, reached as `db.proposals()`. Its queries are spread over this module's
/// files by who uses them (see above), each an `impl Proposals` block of its own.
pub struct Proposals<'a> {
    db: &'a Database,
}

impl<'a> Proposals<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }
}
