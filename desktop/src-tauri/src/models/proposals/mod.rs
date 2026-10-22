//! Engagement proposals: for one new post or comment of a lead, what Claude proposes doing with
//! it, and nothing else. The schema is migrations/0040_proposals.sql.
//!
//! # What a proposal is
//!
//! For a lead's post (`Kind::Comment`), Claude's [`Suggestion`] (a reaction, then a repost, a
//! comment or nothing more, with why) and, when it suggests commenting, three choices of comment,
//! one its pick. For a lead's comment (`Kind::Reply`), three choices of reply. What the user does
//! with it lives elsewhere, never on the proposal:
//!
//! | the user                                   | is                                          |
//! | ------------------------------------------ | ------------------------------------------- |
//! | chooses what to send, to go out later      | a schedule (models::schedules)              |
//! | did it on LinkedIn, or the app did         | an engagement (models::engagements)         |
//! | settled the post or comment                | the activity's `settled_at` (models::activities) |
//!
//! # Its life
//!
//! ```text
//!   writing ──> written
//!      │
//!      └─> failed ──(retry)──> writing
//! ```
//!
//! - `writing`: Claude is writing it (write.rs).
//! - `written`: Claude wrote it; Claude may still revise it with the user in a chat.
//! - `failed`: writing it failed; `error` says why, and retrying writes it again.
//!
//! # Where things are
//!
//! - the enums ([`Kind`], [`Status`], [`Reaction`], [`Action`], [`Part`]), what Claude suggests
//!   ([`Suggestion`]), the choices it wrote ([`Written`]) and the shape every proposal has
//!   (`proposed`) are shared with the API, from packages/core (`xsocial_core::proposals`).
//! - suggestion.rs: a suggestion as stored, in three columns.
//! - proposal.rs: a proposal as read ([`Proposal`], [`Choice`]).
//! - read.rs: reading proposals.
//! - write.rs: what the writer does (src/engagement.rs): opening, suggesting, proposing,
//!   revising, failing and retrying.
//! - queue.rs: pacing the schedules by lead and by day for the publisher (src/publisher.rs), and
//!   recording what it sent.

mod proposal;
mod queue;
mod read;
mod suggestion;
mod write;

#[cfg(test)]
pub(crate) mod fixtures;

pub use proposal::{Choice, Proposal};
pub use xsocial_core::proposals::{Action, Kind, Part, Reaction, Status, Suggestion, Written};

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
