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
//! - the enums ([`Kind`], [`Status`], [`Action`]), what Claude suggests ([`Suggestion`]), the
//!   choices it wrote ([`Written`]) and the shape every proposal has (`proposed`) are shared with
//!   the API, from packages/core (`xsocial_core::proposals`); a reaction and the parts of an
//!   engagement are the engagements' (models/engagements.rs).
//! - proposal.rs: a proposal as read ([`Proposal`], [`Choice`]).
//!
//! The proposals are the org's, on the API (remote/proposals.rs); the table here is only read by
//! the move to the cloud (backup.rs).

pub mod proposal;

pub use proposal::Proposal;
pub use xsocial_core::proposals::{Action, Kind, Status, Suggestion, Written};
