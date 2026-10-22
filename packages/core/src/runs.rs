//! Monitor runs: one pass over every lead, at a schedule slot or on demand.

use crate::text_enum;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The 8am or 1pm schedule.
    Scheduled,
    /// The "Run now" button.
    Manual,
}

text_enum!(Trigger {
    Scheduled => "scheduled",
    Manual => "manual",
});

/// Where a run is. `Partial`: some of its scrapes failed and the rest succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Succeeded,
    Partial,
    Failed,
}

text_enum!(Status {
    Running => "running",
    Succeeded => "succeeded",
    Partial => "partial",
    Failed => "failed",
});
