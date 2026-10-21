//! How the list of leads is doing: how much of it is active, how much answers the user's
//! comments, how far each step of the way gets, and how fast the list grows.
//!
//! Every count but the weeks is over the leads on the list now, and over the last days the
//! analytics look at (`since`, applied by `Leads::standings` in src/models/leads.rs, which says
//! what makes a lead active, engaged, commented on and responding):
//!
//! - **funnel**: each step keeps only the leads of the step before, so each number is part of the
//!   one before it, and the drop from one to the next is where the list is lost:
//!   on the list → active → engaged by the user → responded to the user.
//! - **comments**: of the leads the user commented on, how many responded. Over the leads
//!   commented on only, not over the whole list: a lead the user never commented on had nothing
//!   to respond to. Its `responded` can be a little higher than the funnel's last step, which
//!   only keeps leads that were also active, such as one the user commented on from a post
//!   collected before `since`.
//! - **weeks**: leads added and removed each week, Sunday to Saturday in local time (see
//!   [`FIRST_DAY`]), from the week the first lead was added (at most the last [`WEEKS`]) to this
//!   week, so far.
//! - **unengaged**: the active leads the user engaged with none of, most important first, at most
//!   [`UNENGAGED`] of them (see [`rank`]). All of them number the funnel's `active - engaged`.
//!
//! Pure: the leads, today and the time zone come in as values, so each count is a test.

use std::cmp::Reverse;

use chrono::{DateTime, NaiveDate, TimeZone, Weekday};
use schemars::JsonSchema;
use serde::Serialize;

use crate::models::leads::{Standing, Unengaged};

/// How many weeks of growth the analytics show at most, the latest ones: half a year.
pub const WEEKS: usize = 26;

/// How many of the active leads not engaged with the analytics list at most, the first ones as
/// [`rank`] orders them: a short list to act on, not the whole of it.
pub const UNENGAGED: usize = 10;

/// The day a week starts on: Sunday, as the user's work week runs Sunday to Thursday, so a week's
/// bar holds one working week, its weekend (Friday and Saturday) at the end, and leads added on
/// a Sunday open a new bar rather than ending the one before.
const FIRST_DAY: Weekday = Weekday::Sun;

/// The list of leads, counted. See the module's doc for what each count is over.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Leads {
    pub funnel: Funnel,
    pub comments: Comments,
    /// Oldest first; this week, so far, last.
    pub weeks: Vec<Week>,
    /// The first [`UNENGAGED`] as [`rank`] orders them.
    pub unengaged: Vec<Unengaged>,
}

/// Each step keeps only the leads of the one before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Funnel {
    /// On the list now.
    pub listed: u32,
    /// Of those, the ones that posted or commented.
    pub active: u32,
    /// Of those, the ones the user reacted to, reposted or commented on.
    pub engaged: u32,
    /// Of those, the ones that liked or replied to a comment of the user's.
    pub responded: u32,
}

/// The leads on the list the user commented on, and how many of them responded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Comments {
    pub commented: u32,
    pub responded: u32,
}

/// One week's growth of the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Week {
    /// The week's first day, a Sunday, local: "2026-10-11".
    pub start: String,
    /// Leads added that week, those since removed included.
    pub added: u32,
    /// Leads removed that week and not added back: adding a lead back clears when it was
    /// removed, so it no longer counts here.
    pub removed: u32,
}

/// The list counted, as of `today` in `zone`, with the active leads not engaged with
/// (`unengaged`, from `Leads::unengaged`) ranked.
///
/// For example, three leads on the list, Jane and Sara active, the user commenting on both and
/// only Jane responding, plus Omar, added and removed the same week:
/// `funnel { listed: 2, active: 2, engaged: 2, responded: 1 }`,
/// `comments { commented: 2, responded: 1 }`, and that week `{ added: 3, removed: 1 }`.
pub fn leads<Tz: TimeZone>(
    standings: &[Standing],
    unengaged: Vec<Unengaged>,
    today: NaiveDate,
    zone: &Tz,
) -> Leads {
    let listed: Vec<&Standing> = standings
        .iter()
        .filter(|lead| lead.removed_at.is_none())
        .collect();
    let active: Vec<&Standing> = listed.iter().copied().filter(|lead| lead.active).collect();
    let engaged: Vec<&Standing> = active.iter().copied().filter(|lead| lead.engaged).collect();
    let commented: Vec<&Standing> = listed
        .iter()
        .copied()
        .filter(|lead| lead.commented)
        .collect();
    Leads {
        funnel: Funnel {
            listed: count(listed.len()),
            active: count(active.len()),
            engaged: count(engaged.len()),
            responded: count(engaged.iter().filter(|lead| lead.responded).count()),
        },
        comments: Comments {
            commented: count(commented.len()),
            responded: count(commented.iter().filter(|lead| lead.responded).count()),
        },
        weeks: weeks(standings, today, zone),
        unengaged: rank(unengaged),
    }
}

/// The active leads not engaged with, in the order to engage with them, at most
/// [`UNENGAGED`]: the most activities of high importance, then of medium, then the latest
/// activity, so among equals the lead still warm comes first. A full tie keeps the order they came
/// in, the oldest lead first.
///
/// | lead | high | medium | latest | place |
/// | ---- | ---- | ------ | ------ | ----- |
/// | Jane | 0    | 3      | Oct 20 | 3rd   |
/// | Omar | 1    | 0      | Oct 2  | 2nd   |
/// | Sara | 2    | 0      | Oct 1  | 1st   |
/// | Nada | 0    | 3      | Oct 9  | 4th   |
///
/// Sara before Omar on high, Omar before Jane on high, Jane before Nada on the latest.
pub fn rank(mut unengaged: Vec<Unengaged>) -> Vec<Unengaged> {
    unengaged.sort_by_key(|lead| Reverse((lead.high, lead.medium, lead.latest_at)));
    unengaged.truncate(UNENGAGED);
    unengaged
}

/// Every week from the one the first lead was added in to `today`'s, at most the last [`WEEKS`],
/// oldest first, each with the leads added and removed in it; a week with neither is all zeros,
/// so the chart has a bar for every week. With no leads, just this week.
///
/// For example, today Wednesday Oct 21, leads added on Thursday Oct 8 and Tuesday Oct 20 and one
/// removed on Sunday Oct 18: `[{ start: "2026-10-04", added: 1 }, { start: "2026-10-11" },
/// { start: "2026-10-18", added: 1, removed: 1 }]`.
fn weeks<Tz: TimeZone>(standings: &[Standing], today: NaiveDate, zone: &Tz) -> Vec<Week> {
    let this_week = week_start(today);
    let first = standings
        .iter()
        .filter_map(|lead| local_date(lead.added_at, zone))
        .min()
        .map_or(this_week, week_start);
    let starts: Vec<NaiveDate> = first
        .iter_weeks()
        .take_while(|start| *start <= this_week)
        .collect();
    let shown = starts.len().saturating_sub(WEEKS);
    starts
        .into_iter()
        .skip(shown)
        .map(|start| Week {
            start: start.format("%Y-%m-%d").to_string(),
            added: count_in(standings, start, zone, |lead| Some(lead.added_at)),
            removed: count_in(standings, start, zone, |lead| lead.removed_at),
        })
        .collect()
}

// How many leads have a time, as `when` reads it, in the week starting on `start`.
fn count_in<Tz: TimeZone>(
    standings: &[Standing],
    start: NaiveDate,
    zone: &Tz,
    when: impl Fn(&Standing) -> Option<i64>,
) -> u32 {
    let within = standings
        .iter()
        .filter_map(when)
        .filter_map(|at| local_date(at, zone))
        .filter(|date| week_start(*date) == start)
        .count();
    count(within)
}

// The first day of a day's week, a [`FIRST_DAY`]: Wednesday Oct 21 → Sunday Oct 18; Saturday
// Oct 17 → Sunday Oct 11; a Sunday is its own.
fn week_start(date: NaiveDate) -> NaiveDate {
    date.week(FIRST_DAY).first_day()
}

// The local day of a time in milliseconds; `None` for one out of range.
fn local_date<Tz: TimeZone>(at: i64, zone: &Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp_millis(at).map(|utc| utc.with_timezone(zone).date_naive())
}

// A number of leads as the answer carries it. No list holds 4 billion leads; were one to, the
// count stops at the largest it can hold rather than wrapping around to a small one.
fn count(leads: usize) -> u32 {
    u32::try_from(leads).unwrap_or(u32::MAX)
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

    // A lead added on Oct `day`, nothing happened with it.
    fn added(day: u32) -> Standing {
        Standing {
            added_at: at(day, 12),
            ..Standing::default()
        }
    }

    #[test]
    fn each_funnel_step_keeps_only_the_leads_of_the_one_before() {
        let standings = [
            // Went all the way.
            Standing {
                active: true,
                engaged: true,
                commented: true,
                responded: true,
                ..added(12)
            },
            // Active and engaged, no answer.
            Standing {
                active: true,
                engaged: true,
                ..added(12)
            },
            // Active only.
            Standing {
                active: true,
                ..added(12)
            },
            // Commented on and responded, but not active: from a post collected before the
            // window. Not in the funnel past the list; in the comments.
            Standing {
                engaged: true,
                commented: true,
                responded: true,
                ..added(12)
            },
            // Quiet.
            added(12),
            // Removed: counted nowhere but the weeks, however active.
            Standing {
                removed_at: Some(at(13, 9)),
                active: true,
                engaged: true,
                commented: true,
                responded: true,
                ..added(12)
            },
        ];

        let counted = leads(&standings, Vec::new(), date(14), &zone());

        assert_eq!(
            counted.funnel,
            Funnel {
                listed: 5,
                active: 3,
                engaged: 2,
                responded: 1,
            }
        );
        assert_eq!(
            counted.comments,
            Comments {
                commented: 2,
                responded: 2,
            }
        );
    }

    #[test]
    fn counts_each_week_sunday_to_saturday_by_the_local_day() {
        let standings = [
            // Thursday Oct 8: the week of Sunday Oct 4.
            added(8),
            // Saturday Oct 17, the last day of the week of Sunday Oct 11.
            added(17),
            // 01:00 on Sunday Oct 18 in Cairo is still Saturday Oct 17 in UTC: it is the 18th's
            // week. Removed the same Sunday.
            Standing {
                added_at: at(18, 1),
                removed_at: Some(at(18, 9)),
                ..Standing::default()
            },
            // Tuesday Oct 20.
            added(20),
        ];

        let counted = leads(&standings, Vec::new(), date(21), &zone());

        assert_eq!(
            counted.weeks,
            [
                Week {
                    start: "2026-10-04".to_string(),
                    added: 1,
                    removed: 0,
                },
                Week {
                    start: "2026-10-11".to_string(),
                    added: 1,
                    removed: 0,
                },
                Week {
                    start: "2026-10-18".to_string(),
                    added: 2,
                    removed: 1,
                },
            ]
        );
    }

    #[test]
    fn shows_at_most_the_last_weeks() {
        // A lead added a year before today: 53 weeks, the latest 26 shown.
        let a_year_ago = Standing {
            added_at: zone()
                .with_ymd_and_hms(2025, 10, 21, 12, 0, 0)
                .unwrap()
                .timestamp_millis(),
            ..Standing::default()
        };

        let weeks = leads(&[a_year_ago], Vec::new(), date(21), &zone()).weeks;

        assert_eq!(weeks.len(), WEEKS);
        assert_eq!(
            weeks.last().map(|week| week.start.as_str()),
            Some("2026-10-18")
        );
        assert!(weeks.iter().all(|week| week.added == 0));
    }

    #[test]
    fn has_this_week_alone_without_leads() {
        let counted = leads(&[], Vec::new(), date(21), &zone());

        assert_eq!(counted.funnel, Funnel::default());
        assert_eq!(
            counted.weeks,
            [Week {
                start: "2026-10-18".to_string(),
                ..Week::default()
            }]
        );
    }

    // A lead not engaged with, named `name`, with `high` and `medium` activities of that
    // importance and its latest on Oct `day`.
    fn unengaged(name: &str, high: u32, medium: u32, day: u32) -> Unengaged {
        Unengaged {
            id: name.to_string(),
            linkedin_url: format!("https://www.linkedin.com/in/{name}"),
            name: Some(name.to_string()),
            headline: None,
            picture_url: None,
            activities: high + medium,
            high,
            medium,
            latest_at: at(day, 12),
        }
    }

    // The ids in order.
    fn names(leads: &[Unengaged]) -> Vec<&str> {
        leads.iter().map(|lead| lead.id.as_str()).collect()
    }

    #[test]
    fn ranks_by_high_then_medium_then_the_latest() {
        let leads = vec![
            unengaged("jane", 0, 3, 20),
            unengaged("omar", 1, 0, 2),
            unengaged("sara", 2, 0, 1),
            unengaged("nada", 0, 3, 9),
        ];

        assert_eq!(names(&rank(leads)), ["sara", "omar", "jane", "nada"]);
    }

    #[test]
    fn keeps_the_order_they_came_in_on_a_full_tie() {
        let leads = vec![unengaged("jane", 1, 0, 5), unengaged("omar", 1, 0, 5)];

        assert_eq!(names(&rank(leads)), ["jane", "omar"]);
    }

    #[test]
    fn lists_at_most_the_first_few() {
        // Lead `n` has `n` activities of high importance: the last ones rank first.
        let leads: Vec<Unengaged> = (0..15_u32)
            .map(|n| unengaged(&format!("lead-{n}"), n, 0, 1))
            .collect();

        let ranked = rank(leads);

        assert_eq!(ranked.len(), UNENGAGED);
        assert_eq!(ranked.first().map(|lead| lead.high), Some(14));
        assert_eq!(ranked.last().map(|lead| lead.high), Some(5));
    }
}
