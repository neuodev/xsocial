//! How a lead and its owner stand, as the stage's rule reads it: what the owner did, what the lead
//! did back, how the two are connected and what the members marked, each event with its time, so
//! the rule itself counts what falls in its windows. The API reads one lead's relationship in one
//! query (`stages::refresh`), and every lead's once to preview another rule's numbers, which
//! needs no other query.

use super::connection::ConnectionState;
use super::mark::Mark;
use crate::engagements::Part;

/// How one lead and its owner (`leads.owner_id`) stand: another member's comments and
/// connection never count for its stage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relationship {
    /// Whether the lead is archived (`leads.archived_at` set).
    pub archived: bool,
    /// The marks any member put on the lead, each once.
    pub marks: Vec<Mark>,
    /// The owner's connection with the lead, as a page last showed it; `None` when never read.
    pub connection: Option<Connection>,
    /// What the lead did toward the owner, in any order.
    pub signals: Vec<Signal>,
    /// What the owner did on the lead's activities, ever, in any order: none means the owner
    /// never engaged with the lead.
    pub engagements: Vec<Engagement>,
}

/// One part of an engagement the owner made on one of the lead's activities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Engagement {
    /// A reaction, a repost or a comment (a reply to the lead's comment is a comment too).
    pub part: Part,
    /// When the owner made it, in milliseconds.
    pub at: i64,
}

/// The owner's connection with a lead, as a page last showed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub state: ConnectionState,
    /// Since when it has been in this state: the first reading that showed it, in milliseconds.
    /// For an invitation, when it was first seen pending, which its age is counted from.
    pub since: i64,
}

/// One thing the lead did toward the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signal {
    pub kind: SignalKind,
    /// When the lead did it, in milliseconds.
    pub at: i64,
}

/// What kind of thing the lead did toward the owner. Only the rule reads it, so it is never
/// stored or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    /// They replied to the owner's comment (`responses`, a reply by the lead).
    Reply,
    /// They reacted to the owner's comment (`responses`, a reaction by the lead).
    Reaction,
    /// They viewed the owner's profile (`profile_views`).
    View,
}
