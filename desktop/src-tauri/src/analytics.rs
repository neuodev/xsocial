//! How engagement goes, day by day: of the activities collected each day, how many got a
//! proposal, and what became of those so far: commented on, reacted to or reposted, scheduled,
//! skipped, still to review, being written, or failed to be written.
//!
//! A day is the local day the activity was collected, and each activity is counted as it stands
//! now: a post collected on Monday and commented on Tuesday counts as one of Monday's comments.
//! So a day's numbers say what came of what was collected that day, and keep changing while its
//! activities wait for the user.
//!
//! Pure: the activities and the time zone come in as values, so each day is a test.
//!
//! How the list of leads itself is doing is counted in [`leads`], and what checking it costs on
//! Apify against what it brings, in [`costs`].

pub mod costs;
pub mod leads;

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
    /// Commented on (or replied to) on LinkedIn, by the app or by hand.
    pub commented: u32,
    /// Reacted to or reposted, without a comment.
    pub engaged: u32,
    /// Something waits to go out for it, nothing done yet.
    pub scheduled: u32,
    /// Settled with nothing done on it.
    pub skipped: u32,
    /// Written, waiting for the user.
    pub to_review: u32,
    /// Still being written.
    pub writing: u32,
    /// Failed to be written.
    pub failed: u32,
}

/// What became of one collected activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// No proposal answers it.
    Unproposed,
    Commented,
    Engaged,
    Scheduled,
    Skipped,
    ToReview,
    Writing,
    Failed,
}

/// An activity's outcome, the furthest it got: what was done on LinkedIn first (a comment is the
/// bigger step than a reaction or repost), then what waits to go out, then whether the user
/// settled it, and last where writing its proposal stands. A cancelled proposal answers nothing.
///
/// | proposal        | commented | engaged | scheduled | settled | outcome     |
/// | --------------- | --------- | ------- | --------- | ------- | ----------- |
/// | none, cancelled | any       | any     | any       | any     | unproposed  |
/// | any      | yes       | any     | any       | any     | commented   |
/// | any             | no        | yes     | any       | any     | engaged     |
/// | any             | no        | no      | yes       | any     | scheduled   |
/// | any             | no        | no      | no        | yes     | skipped     |
/// | written         | no        | no      | no        | no      | to review   |
/// | writing         | no        | no      | no        | no      | writing     |
/// | failed          | no        | no      | no        | no      | failed      |
fn outcome(activity: &Collected) -> Outcome {
    let writing = match activity.proposal {
        None | Some(Status::Cancelled) => return Outcome::Unproposed,
        Some(Status::Written) => Outcome::ToReview,
        Some(Status::Writing) => Outcome::Writing,
        Some(Status::Failed) => Outcome::Failed,
    };
    if activity.commented {
        return Outcome::Commented;
    }
    if activity.engaged {
        return Outcome::Engaged;
    }
    if activity.scheduled {
        return Outcome::Scheduled;
    }
    if activity.settled {
        return Outcome::Skipped;
    }
    writing
}

impl Day {
    // The day with one more activity, counted by its outcome.
    fn count(mut self, outcome: Outcome) -> Self {
        self.collected += 1;
        let tally = match outcome {
            Outcome::Unproposed => return self,
            Outcome::Commented => &mut self.commented,
            Outcome::Engaged => &mut self.engaged,
            Outcome::Scheduled => &mut self.scheduled,
            Outcome::Skipped => &mut self.skipped,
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
/// For example, Oct 11 to Oct 12, with two posts collected on the 12th, one commented on and one
/// still to review: `[{ date: "2026-10-11", all 0 }, { date: "2026-10-12", collected: 2,
/// proposed: 2, commented: 1, to_review: 1 }]`.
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

    // An activity collected at `at`, answered by a proposal in `proposal`, nothing done on it.
    fn activity(at: i64, proposal: Option<Status>) -> Collected {
        Collected {
            at,
            proposal,
            ..Collected::default()
        }
    }

    #[test]
    fn counts_each_day_by_outcome() {
        let written = activity(at(12, 8), Some(Status::Written));
        let collected = [
            Collected {
                commented: true,
                engaged: true,
                ..written
            },
            Collected {
                engaged: true,
                settled: true,
                ..written
            },
            Collected {
                scheduled: true,
                ..written
            },
            Collected {
                settled: true,
                ..written
            },
            written,
            activity(at(12, 13), Some(Status::Writing)),
            activity(at(12, 13), Some(Status::Failed)),
            activity(at(12, 13), None),
            Collected {
                commented: true,
                ..activity(at(12, 13), Some(Status::Cancelled))
            },
        ];

        let counted = days(&collected, date(12), date(12), &zone());

        assert_eq!(
            counted,
            [Day {
                date: "2026-10-12".to_string(),
                collected: 9,
                proposed: 7,
                commented: 1,
                engaged: 1,
                scheduled: 1,
                skipped: 1,
                to_review: 1,
                writing: 1,
                failed: 1,
            }]
        );
    }

    #[test]
    fn has_every_day_and_counts_by_the_local_day() {
        // 01:00 on the 12th in Cairo is still the 11th in UTC: it is the 12th's.
        let collected = [activity(at(12, 1), Some(Status::Written))];

        let counted = days(&collected, date(10), date(12), &zone());

        let dates: Vec<&str> = counted.iter().map(|day| day.date.as_str()).collect();
        assert_eq!(dates, ["2026-10-10", "2026-10-11", "2026-10-12"]);
        let collected: Vec<u32> = counted.iter().map(|day| day.collected).collect();
        assert_eq!(collected, [0, 0, 1]);
    }
}
