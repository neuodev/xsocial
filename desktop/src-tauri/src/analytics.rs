//! How engagement goes, day by day: of the activities collected each day, how many got a
//! proposal, and what became of those proposals so far: approved, settled with a reaction or a
//! repost instead of a comment, declined, still to review, being written, or failed.
//!
//! A day is the local day the activity was collected, and each proposal is counted as it stands
//! now: a post collected on Monday and approved on Tuesday counts as one of Monday's approvals.
//! So a day's numbers say what came of what was collected that day, and keep changing while its
//! proposals wait for the user.
//!
//! Pure: the activities and the time zone come in as values, so each day is a test.

use chrono::{DateTime, NaiveDate, TimeZone};
use schemars::JsonSchema;
use serde::Serialize;

use crate::models::activities::Collected;
use crate::models::proposals::Status;

/// One day's numbers. `proposed` is the sum of the outcomes after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// The local day, "2026-10-12".
    pub date: String,
    /// Activities collected: posts and comments.
    pub collected: u32,
    /// Of those, the ones answered by a proposal.
    pub proposed: u32,
    /// Approved: queued to be published, or published.
    pub approved: u32,
    /// Settled with a reaction or a repost instead of a comment.
    pub engaged: u32,
    /// Declined without a reaction or a repost.
    pub declined: u32,
    /// Waiting for the user.
    pub to_review: u32,
    /// Still being written.
    pub writing: u32,
    /// Failed to be written or published.
    pub failed: u32,
}

/// What became of one collected activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// No proposal answers it.
    Unproposed,
    Approved,
    Engaged,
    Declined,
    ToReview,
    Writing,
    Failed,
}

/// An activity's outcome, from its proposal's status and whether the user reacted or reposted.
/// Reacting to or reposting a post settles its proposal as declined (models::proposals::react),
/// so a declined one the user engaged with is told apart. An approved one stays approved even if
/// they also reacted: the comment is the bigger step.
///
/// | proposal  | engaged | outcome       |
/// | --------- | ------- | ------------- |
/// | none      | any     | unproposed    |
/// | queued    | any     | approved      |
/// | published | any     | approved      |
/// | declined  | yes     | engaged       |
/// | declined  | no      | declined      |
/// | proposed  | any     | to review     |
/// | writing   | any     | writing       |
/// | failed    | any     | failed        |
fn outcome(activity: &Collected) -> Outcome {
    match (activity.proposal, activity.engaged) {
        (None, _) => Outcome::Unproposed,
        (Some(Status::Queued | Status::Published), _) => Outcome::Approved,
        (Some(Status::Declined), true) => Outcome::Engaged,
        (Some(Status::Declined), false) => Outcome::Declined,
        (Some(Status::Proposed), _) => Outcome::ToReview,
        (Some(Status::Writing), _) => Outcome::Writing,
        (Some(Status::Failed), _) => Outcome::Failed,
    }
}

impl Day {
    // The day with one more activity, counted by its outcome.
    fn count(mut self, outcome: Outcome) -> Self {
        self.collected += 1;
        let tally = match outcome {
            Outcome::Unproposed => return self,
            Outcome::Approved => &mut self.approved,
            Outcome::Engaged => &mut self.engaged,
            Outcome::Declined => &mut self.declined,
            Outcome::ToReview => &mut self.to_review,
            Outcome::Writing => &mut self.writing,
            Outcome::Failed => &mut self.failed,
        };
        *tally += 1;
        self.proposed += 1;
        self
    }
}

/// Every day from `first` to `last` (local days in `zone`), oldest first, each with the
/// activities collected that day counted by outcome; a day with none is all zeros, so a chart
/// has a point for every day. Activities outside the days are left out.
///
/// For example, Oct 11 to Oct 12, with two posts collected on the 12th, one approved and one
/// still to review: `[{ date: "2026-10-11", all 0 }, { date: "2026-10-12", collected: 2,
/// proposed: 2, approved: 1, to_review: 1 }]`.
pub fn days<Tz: TimeZone>(
    collected: &[Collected],
    first: NaiveDate,
    last: NaiveDate,
    zone: &Tz,
) -> Vec<Day> {
    first
        .iter_days()
        .take_while(|day| *day <= last)
        .map(|date| {
            let empty = Day {
                date: date.format("%Y-%m-%d").to_string(),
                ..Day::default()
            };
            collected
                .iter()
                .filter(|activity| local_date(activity.at, zone) == Some(date))
                .fold(empty, |day, activity| day.count(outcome(activity)))
        })
        .collect()
}

// The local day of a time in milliseconds; `None` for one out of range.
fn local_date<Tz: TimeZone>(at: i64, zone: &Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp_millis(at).map(|utc| utc.with_timezone(zone).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    // Cairo's offset, so a local day differs from the UTC one and a mix-up would show.
    fn zone() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    // 2026-10-`day` at `hour`:00 in [`zone`], in milliseconds.
    fn at(day: u32, hour: u32) -> i64 {
        zone()
            .with_ymd_and_hms(2026, 10, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    fn activity(at: i64, proposal: Option<Status>, engaged: bool) -> Collected {
        Collected {
            at,
            proposal,
            engaged,
        }
    }

    #[test]
    fn counts_each_day_by_outcome() {
        let collected = [
            activity(at(12, 8), Some(Status::Published), false),
            activity(at(12, 8), Some(Status::Queued), true),
            activity(at(12, 9), Some(Status::Declined), true),
            activity(at(12, 9), Some(Status::Declined), false),
            activity(at(12, 13), Some(Status::Proposed), false),
            activity(at(12, 13), Some(Status::Writing), false),
            activity(at(12, 13), Some(Status::Failed), false),
            activity(at(12, 13), None, false),
        ];

        let counted = days(&collected, date(12), date(12), &zone());

        assert_eq!(
            counted,
            [Day {
                date: "2026-10-12".to_string(),
                collected: 8,
                proposed: 7,
                approved: 2,
                engaged: 1,
                declined: 1,
                to_review: 1,
                writing: 1,
                failed: 1,
            }]
        );
    }

    #[test]
    fn has_every_day_and_counts_by_the_local_day() {
        // 01:00 on the 12th in Cairo is still the 11th in UTC: it is the 12th's.
        let collected = [activity(at(12, 1), Some(Status::Proposed), false)];

        let counted = days(&collected, date(10), date(12), &zone());

        let dates: Vec<&str> = counted.iter().map(|day| day.date.as_str()).collect();
        assert_eq!(dates, ["2026-10-10", "2026-10-11", "2026-10-12"]);
        let collected: Vec<u32> = counted.iter().map(|day| day.collected).collect();
        assert_eq!(collected, [0, 0, 1]);
    }
}
