//! Schedules: the parts of an approved proposal, each waiting to be sent through Publora at its
//! due time. Their life is drawn at the top of the desktop's src/models/schedules.rs.

use crate::text_enum;

/// Where a schedule stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for its due time.
    Scheduled,
    /// Claimed by a sender, which only one holds, so it cannot go out twice.
    Sending,
    /// Sent, as its engagement.
    Done,
    /// Sending it failed; `error` says why.
    Failed,
    /// No longer to be sent: the user took it back, or made it by hand first.
    Cancelled,
}

text_enum!(Status {
    Scheduled => "scheduled",
    Sending => "sending",
    Done => "done",
    Failed => "failed",
    Cancelled => "cancelled",
});
