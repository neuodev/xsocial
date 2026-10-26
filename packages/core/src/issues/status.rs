//! Where an issue stands (docs/issues.md, §3.1): six fixed statuses, Linear's, the same in every
//! org, and when an issue was started and completed, which follow from them.

use crate::text_enum;

/// Where an issue stands, in the order the lists group them: the backlog first, the closed last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Not planned yet: the backlog.
    Backlog,
    /// Planned, not started.
    Todo,
    InProgress,
    InReview,
    Done,
    /// Given up on: closed, but not done.
    Canceled,
}

text_enum!(Status {
    Backlog => "backlog",
    Todo => "todo",
    InProgress => "in-progress",
    InReview => "in-review",
    Done => "done",
    Canceled => "canceled",
});

/// Every status, in the lists' order (a status's place here is its rank: `backlog` 0,
/// `canceled` 5).
pub const STATUSES: [Status; 6] = [
    Status::Backlog,
    Status::Todo,
    Status::InProgress,
    Status::InReview,
    Status::Done,
    Status::Canceled,
];

impl Status {
    /// The status of `text`; none for a text no status has.
    ///
    ///   "in-review" → InReview; "In review" → none
    pub fn of(text: &str) -> Option<Status> {
        STATUSES.into_iter().find(|status| status.as_str() == text)
    }

    /// Whether an issue of this status is closed (done or canceled) rather than open.
    pub fn is_closed(self) -> bool {
        matches!(self, Status::Done | Status::Canceled)
    }

    /// Whether an issue of this status is being worked on: in progress or in review.
    pub fn is_started(self) -> bool {
        matches!(self, Status::InProgress | Status::InReview)
    }
}

/// When an issue was started and completed, in milliseconds; each none until it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stamps {
    /// The first time it was in progress or in review; kept from then on, whatever comes after.
    pub started_at: Option<i64>,
    /// When it last closed (done or canceled); none while it is open.
    pub completed_at: Option<i64>,
}

/// An issue's stamps once its status is `status` at `now`, from the ones it had (`Stamps::default()`
/// for a new issue). Closing it twice in a row (done, then canceled) keeps the first close.
///
/// | had (started, completed) | status        | now | stamps (started, completed) |
/// | ------------------------ | ------------- | --- | --------------------------- |
/// | none, none               | `todo`        | 5   | none, none                  |
/// | none, none               | `in-progress` | 5   | 5, none                     |
/// | 5, none                  | `in-review`   | 9   | 5, none                     |
/// | 5, none                  | `done`        | 9   | 5, 9                        |
/// | none, none               | `canceled`    | 9   | none, 9                     |
/// | 5, 9                     | `canceled`    | 12  | 5, 9                        |
/// | 5, 9                     | `todo`        | 12  | 5, none                     |
pub fn stamped(had: Stamps, status: Status, now: i64) -> Stamps {
    // Started: the first time it is worked on; never cleared, so an issue sent back to the
    // backlog still says it was once begun.
    let started_at = match had.started_at {
        None if status.is_started() => Some(now),
        started => started,
    };

    // Completed: while it is closed, since it first closed; cleared as it opens again.
    let completed_at = if status.is_closed() {
        had.completed_at.or(Some(now))
    } else {
        None
    };

    Stamps {
        started_at,
        completed_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamps(started_at: Option<i64>, completed_at: Option<i64>) -> Stamps {
        Stamps {
            started_at,
            completed_at,
        }
    }

    #[test]
    fn stamps_an_issue_as_it_starts_and_closes() {
        let new = Stamps::default();

        assert_eq!(stamped(new, Status::Todo, 5), stamps(None, None));
        assert_eq!(stamped(new, Status::InProgress, 5), stamps(Some(5), None));
        assert_eq!(
            stamped(stamps(Some(5), None), Status::InReview, 9),
            stamps(Some(5), None)
        );
        assert_eq!(
            stamped(stamps(Some(5), None), Status::Done, 9),
            stamps(Some(5), Some(9))
        );
        assert_eq!(stamped(new, Status::Canceled, 9), stamps(None, Some(9)));
    }

    #[test]
    fn keeps_the_first_close_and_clears_it_as_the_issue_opens() {
        let done = stamps(Some(5), Some(9));

        assert_eq!(stamped(done, Status::Canceled, 12), done, "closed twice");
        assert_eq!(stamped(done, Status::Todo, 12), stamps(Some(5), None));
    }

    #[test]
    fn closes_only_done_and_canceled_issues() {
        let closed: Vec<Status> = STATUSES.into_iter().filter(|s| s.is_closed()).collect();

        assert_eq!(closed, [Status::Done, Status::Canceled]);
    }

    #[test]
    fn reads_every_status_back_from_its_text() {
        for status in STATUSES {
            assert_eq!(Status::of(status.as_str()), Some(status));
        }
        assert_eq!(Status::of("In review"), None);
    }
}
