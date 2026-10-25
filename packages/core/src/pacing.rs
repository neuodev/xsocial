//! When an approved engagement is published. Parts go out one at a time, a random gap apart, at
//! any hour of the day or night, so approving ten at once does not post ten in a minute, which
//! reads as a bot. "Post now" skips the queue. How long the gaps are, and when the publisher
//! may send, is the member's pace (`crate::limits`): 10 to 20 minutes until LinkedIn limits
//! their account.
//!
//! The rules are pure: the randomness comes in as a number and the time zone as a value, so
//! they are tested without chance and the same on every computer. The time zone only counts
//! days, for the most a lead gets in one ([`slot`]): the API passes the member's own
//! (chrono-tz), as a Worker's `Local` is UTC.

use chrono::{DateTime, Days, NaiveTime, TimeZone};

const MINUTE: i64 = 60 * 1000;

/// The shortest gap between two published parts, before a limit stretches it.
pub const MIN_GAP: i64 = 10 * MINUTE;

/// The longest gap between two published parts, before a limit stretches it.
pub const MAX_GAP: i64 = 20 * MINUTE;

/// The shortest and longest gap between two published parts, in milliseconds: [`Gaps::BASE`]
/// until a limit stretches them (`crate::limits::Pace::gaps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gaps {
    pub min: i64,
    pub max: i64,
}

impl Gaps {
    /// 10 to 20 minutes.
    pub const BASE: Gaps = Gaps {
        min: MIN_GAP,
        max: MAX_GAP,
    };

    /// One gap, from the shortest (`random` 0) to the longest (1), clamped into that range: at
    /// 20–40 minutes, 0.5 → 20 + (40 − 20) × 0.5 = 30 minutes.
    pub fn draw(&self, random: f64) -> i64 {
        self.min + ((self.max - self.min) as f64 * random.clamp(0.0, 1.0)).round() as i64
    }
}

/// When a newly approved part is due: `gap` (one [`Gaps::draw`]) after the latest one already
/// queued, or after now when the queue is empty or its latest is overdue.
///
/// | latest queued | now   | gap    | due                     |
/// | ------------- | ----- | ------ | ----------------------- |
/// | none          | 12:00 | 10 min | 12:10                   |
/// | none          | 12:00 | 15 min | 12:15                   |
/// | 14:00         | 12:00 | 10 min | 14:10, after the queue  |
/// | 11:00 (late)  | 12:00 | 10 min | 12:10, after now        |
/// | none          | 23:55 | 15 min | 0:10 the next day       |
/// | none          | 03:00 | 10 min | 3:10, at night too      |
pub fn due(latest_queued: Option<i64>, now: i64, gap: i64) -> i64 {
    // The queue's end, or now when it is empty or already behind: 14:00 queued at 12:00 → 14:00;
    // 11:00 queued at 12:00 → 12:00.
    let after = latest_queued.map_or(now, |latest| latest.max(now));
    after + gap
}

/// One local day, as the milliseconds it starts at and the next day starts at: where the most a
/// lead gets in a day ([`slot`]) is counted. E.g. 2026-10-14 in Cairo is 2026-10-13T21:00Z to
/// 2026-10-14T21:00Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub start: i64,
    pub end: i64,
}

impl Day {
    /// Whether `at` falls on it: from its start, up to but not including its end.
    pub fn holds(&self, at: i64) -> bool {
        (self.start..self.end).contains(&at)
    }
}

/// The local day `at` falls on, in `zone`.
pub fn day_of<Tz: TimeZone>(at: i64, zone: &Tz) -> Day {
    // A local date's first moment, in milliseconds: its midnight, or the first instant after it
    // on a night the clocks skip it.
    let start_of = |date: chrono::NaiveDate| {
        let midnight = date.and_time(NaiveTime::MIN);
        zone.from_local_datetime(&midnight)
            .earliest()
            .map_or(at, |time| time.timestamp_millis())
    };
    let Some(local) = local(at, zone) else {
        return Day { start: at, end: at };
    };
    let today = local.date_naive();
    Day {
        start: start_of(today),
        end: start_of(today + Days::new(1)),
    }
}

/// How many days ahead [`slot`] looks for one with room: a year, far more than any queue, so a
/// lead with hundreds queued still gets a time rather than none.
const LOOK_AHEAD: u32 = 366;

/// When one part of a lead's proposal is due, when the user allows at most `limit` proposals per
/// lead a day (Settings; `None` for no limit): on the first day, from today, the lead has room
/// (`used_on` of the day, the lead's other proposals due or made then, is under `limit`), a
/// [`due`] gap after the latest part due that day of anyone's (`latest_on`), if that still falls
/// on that day. Each day keeps its own queue, so a lead at their limit waits for a later day
/// without holding up the others today.
///
/// With 10 approved for Jane, a limit of 3 and an empty queue, at 12:00: 3 go today at about
/// 12:15, 12:30, 12:45, 3 tomorrow from about 0:15, 3 the day after, and the last on the fourth
/// day; John's, approved after them, still goes today at about 13:00.
///
/// | limit | Jane's today | today's latest | due                                   |
/// | ----- | ------------ | -------------- | ------------------------------------- |
/// | none  | 7            | 14:00          | about 14:15 today, as [`due`] alone    |
/// | 3     | 2            | 14:00          | about 14:15 today                      |
/// | 3     | 3            | 14:00          | about 0:15 tomorrow, its queue empty   |
/// | 3     | 0            | 23:55          | tomorrow: a gap on is past midnight    |
///
/// `gap` is the gap after the part before it (one [`Gaps::draw`] of the member's gaps); `now`
/// the soonest it may go (the end of a pause, if the member is paused). The two questions may
/// be asked of a database, so they may fail; the first failure is returned as it is.
pub fn slot<Tz: TimeZone, E>(
    now: i64,
    gap: i64,
    zone: &Tz,
    limit: Option<u32>,
    mut latest_on: impl FnMut(Day) -> Result<Option<i64>, E>,
    mut used_on: impl FnMut(Day) -> Result<u32, E>,
) -> Result<i64, E> {
    let mut day = day_of(now, zone);
    // What it falls back to after a year of full days: a gap after today's queue.
    let mut at = due(latest_on(day)?, now, gap);
    for _ in 0..LOOK_AHEAD {
        // A day is full when the lead's other proposals due or made on it reach the limit:
        // 3 of a limit of 3.
        let full = match limit {
            Some(limit) => used_on(day)? >= limit,
            None => false,
        };
        // A gap after the day's queue, or after its start for a later day (0:00 + 15 min →
        // 0:15); kept if it still falls on that day, else the next day is tried.
        if !full {
            at = due(latest_on(day)?, now.max(day.start), gap);
            if day_of(at, zone) == day {
                return Ok(at);
            }
        }
        day = day_of(day.end, zone);
    }
    Ok(at)
}

fn local<Tz: TimeZone>(at: i64, zone: &Tz) -> Option<DateTime<Tz>> {
    DateTime::from_timestamp_millis(at).map(|utc| utc.with_timezone(zone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    // Cairo's offset, so local times differ from UTC and a mix-up would show.
    fn zone() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    // 2026-10-`day` at `hour`:`minute` in [`zone`], in milliseconds.
    fn at(day: u32, hour: u32, minute: u32) -> i64 {
        zone()
            .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
            .unwrap()
            .timestamp_millis()
    }

    const MIN: i64 = 60 * 1000;

    #[test]
    fn draws_a_gap_within_the_gaps() {
        let stretched = Gaps {
            min: 20 * MIN,
            max: 40 * MIN,
        };

        assert_eq!(Gaps::BASE.draw(0.0), 10 * MIN);
        assert_eq!(Gaps::BASE.draw(1.0), 20 * MIN);
        assert_eq!(Gaps::BASE.draw(0.5), 15 * MIN);
        assert_eq!(stretched.draw(0.5), 30 * MIN);
        assert_eq!(Gaps::BASE.draw(-1.0), 10 * MIN);
        assert_eq!(Gaps::BASE.draw(2.0), 20 * MIN);
    }

    #[test]
    fn spaces_the_first_part_after_now() {
        assert_eq!(due(None, at(10, 12, 0), 10 * MIN), at(10, 12, 10));
        assert_eq!(due(None, at(10, 12, 0), 15 * MIN), at(10, 12, 15));
    }

    #[test]
    fn spaces_the_next_part_after_the_queue() {
        let queued = Some(at(10, 14, 0));

        assert_eq!(due(queued, at(10, 12, 0), 10 * MIN), at(10, 14, 10));
    }

    #[test]
    fn does_not_space_after_an_overdue_part() {
        let overdue = Some(at(10, 11, 0));

        assert_eq!(due(overdue, at(10, 12, 0), 10 * MIN), at(10, 12, 10));
    }

    #[test]
    fn schedules_at_any_hour() {
        assert_eq!(due(None, at(10, 3, 0), 10 * MIN), at(10, 3, 10));
        assert_eq!(due(None, at(10, 23, 55), 15 * MIN), at(11, 0, 10));
    }

    #[test]
    fn knows_where_a_local_day_starts_and_ends() {
        let day = day_of(at(10, 12, 0), &zone());
        assert_eq!(
            day,
            Day {
                start: at(10, 0, 0),
                end: at(11, 0, 0),
            }
        );
        assert_eq!(day_of(at(10, 0, 0), &zone()).start, at(10, 0, 0));
        assert_eq!(day_of(at(10, 23, 59), &zone()).end, at(11, 0, 0));
        assert!(day.holds(at(10, 0, 0)) && day.holds(at(10, 23, 59)));
        assert!(!day.holds(at(11, 0, 0)));
    }

    // A queue for `slot`: the latest part due each day, and how many of the lead's proposals
    // are due or made each day, both by the day's start.
    struct Queue {
        latest: Vec<(i64, i64)>,
        used: Vec<(i64, u32)>,
    }

    impl Queue {
        fn slot(&self, now: i64, limit: Option<u32>) -> i64 {
            let find = |list: &[(i64, i64)], day: Day| {
                list.iter()
                    .find(|(start, _)| *start == day.start)
                    .map(|(_, at)| *at)
            };
            let slotted: Result<i64, ()> = slot(
                now,
                10 * MIN,
                &zone(),
                limit,
                |day| Ok(find(&self.latest, day)),
                |day| {
                    Ok(self
                        .used
                        .iter()
                        .find(|(start, _)| *start == day.start)
                        .map_or(0, |(_, used)| *used))
                },
            );
            slotted.unwrap()
        }
    }

    #[test]
    fn slots_as_due_does_without_a_limit_or_under_it() {
        let queue = Queue {
            latest: vec![(at(10, 0, 0), at(10, 14, 0))],
            used: vec![(at(10, 0, 0), 7)],
        };

        assert_eq!(queue.slot(at(10, 12, 0), None), at(10, 14, 10));
        assert_eq!(queue.slot(at(10, 12, 0), Some(8)), at(10, 14, 10));
    }

    #[test]
    fn moves_a_lead_at_their_limit_to_the_first_day_with_room() {
        let queue = Queue {
            // Others fill today until 14:00 and tomorrow until 9:30.
            latest: vec![(at(10, 0, 0), at(10, 14, 0)), (at(11, 0, 0), at(11, 9, 30))],
            // Jane has 3 today and 3 tomorrow.
            used: vec![(at(10, 0, 0), 3), (at(11, 0, 0), 3)],
        };

        assert_eq!(queue.slot(at(10, 12, 0), Some(4)), at(10, 14, 10));
        assert_eq!(queue.slot(at(10, 12, 0), Some(3)), at(12, 0, 10));
    }

    #[test]
    fn goes_after_the_days_queue_when_a_lead_moves_to_a_later_day() {
        let queue = Queue {
            latest: vec![(at(11, 0, 0), at(11, 9, 30))],
            used: vec![(at(10, 0, 0), 3)],
        };

        assert_eq!(queue.slot(at(10, 12, 0), Some(3)), at(11, 9, 40));
    }

    #[test]
    fn moves_to_the_next_day_once_a_gap_passes_midnight() {
        let queue = Queue {
            latest: vec![(at(10, 0, 0), at(10, 23, 55))],
            used: Vec::new(),
        };

        assert_eq!(queue.slot(at(10, 12, 0), Some(3)), at(11, 0, 10));
    }
}
