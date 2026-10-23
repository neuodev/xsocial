//! When an approved comment is published. Comments go out one at a time, a random gap apart and
//! only in working hours, so approving ten at once does not post ten in a minute, or at 3am,
//! which reads as a bot. "Post now" skips the queue, not the working hours.
//!
//! The rules are pure: the randomness comes in as a number and the time zone as a value, so
//! they are tested without chance and the same on every computer. The desktop passes `Local`;
//! the API, the member's own time zone (chrono-tz), as a Worker's `Local` is UTC.

use chrono::{DateTime, Days, NaiveTime, TimeZone, Timelike};

const MINUTE: i64 = 60 * 1000;

/// The shortest gap between two published comments.
pub const MIN_GAP: i64 = 10 * MINUTE;

/// The longest gap between two published comments.
pub const MAX_GAP: i64 = 20 * MINUTE;

/// The hour working hours open, local time: comments go out from 9:00…
pub const OPENS: u32 = 9;

/// …until 21:00, local time.
pub const CLOSES: u32 = 21;

/// When a newly approved comment is due: a random gap, from [`MIN_GAP`] to [`MAX_GAP`], after
/// the latest one already queued, or after now when the queue is empty or its latest is
/// overdue. `random` is a number from 0 (the shortest gap) to 1 (the longest). A time outside
/// working hours moves to when they next open, plus the gap's random part, so the first
/// comments of a morning do not all land at 9:00 sharp.
///
/// | latest queued | now   | random | due                                    |
/// | ------------- | ----- | ------ | -------------------------------------- |
/// | none          | 12:00 | 0      | 12:10                                  |
/// | none          | 12:00 | 1      | 12:20                                  |
/// | none          | 12:00 | 0.5    | 12:15                                  |
/// | 14:00         | 12:00 | 0      | 14:10, after the queue                 |
/// | 11:00 (late)  | 12:00 | 0      | 12:10, after now                       |
/// | none          | 20:55 | 0.5    | 9:05 the next day, not 21:10           |
/// | none          | 08:00 | 0      | 9:00 the same day, not 8:10            |
/// | none          | 23:00 | 1      | 9:10 the next day                      |
pub fn due<Tz: TimeZone>(latest_queued: Option<i64>, now: i64, random: f64, zone: &Tz) -> i64 {
    let after = latest_queued.map_or(now, |latest| latest.max(now));
    let spread = ((MAX_GAP - MIN_GAP) as f64 * random.clamp(0.0, 1.0)).round() as i64;
    let due = after + MIN_GAP + spread;
    if in_hours(due, zone) {
        return due;
    }
    next_opening(due, zone) + spread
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
/// in that day's working hours. Each day keeps its own queue, so a lead at their limit waits
/// for a later day without holding up the others today.
///
/// With 10 approved for Jane, a limit of 3 and an empty queue, at 12:00: 3 go today at about
/// 12:15, 12:30, 12:45, 3 tomorrow from about 9:05, 3 the day after, and the last on the fourth
/// day; John's, approved after them, still goes today at about 13:00.
///
/// | limit | Jane's today | today's latest | due                                   |
/// | ----- | ------------ | -------------- | ------------------------------------- |
/// | none  | 7            | 14:00          | about 14:15 today, as [`due`] alone    |
/// | 3     | 2            | 14:00          | about 14:15 today                      |
/// | 3     | 3            | 14:00          | about 9:05 tomorrow, its queue empty   |
/// | 3     | 0            | 20:55          | tomorrow: today's hours are over       |
///
/// The two questions may be asked of a database, so they may fail; the first failure is
/// returned as it is.
pub fn slot<Tz: TimeZone, E>(
    now: i64,
    random: f64,
    zone: &Tz,
    limit: Option<u32>,
    mut latest_on: impl FnMut(Day) -> Result<Option<i64>, E>,
    mut used_on: impl FnMut(Day) -> Result<u32, E>,
) -> Result<i64, E> {
    let mut day = day_of(now, zone);
    let mut at = due(latest_on(day)?, now, random, zone);
    for _ in 0..LOOK_AHEAD {
        let full = match limit {
            Some(limit) => used_on(day)? >= limit,
            None => false,
        };
        if !full {
            at = due(latest_on(day)?, now.max(day.start), random, zone);
            if day_of(at, zone) == day {
                return Ok(at);
            }
        }
        day = day_of(day.end, zone);
    }
    Ok(at)
}

/// Whether the publisher may publish a due comment at `now`: in working hours, and at least
/// [`MIN_GAP`] after the last one it published. The gap holds even for comments that are all
/// overdue at once, after the computer slept through their times, and for "Post now".
///
/// | now   | last published | may publish                   |
/// | ----- | -------------- | ----------------------------- |
/// | 08:59 | none           | no, before working hours      |
/// | 09:00 | none           | yes                           |
/// | 20:59 | none           | yes                           |
/// | 21:00 | none           | no, after working hours       |
/// | 12:00 | 11:51          | no, 9 minutes is too soon     |
/// | 12:00 | 11:50          | yes                           |
pub fn may_publish<Tz: TimeZone>(now: i64, last_published: Option<i64>, zone: &Tz) -> bool {
    in_hours(now, zone) && last_published.is_none_or(|last| now - last >= MIN_GAP)
}

/// The first moment from `now` on the publisher may publish ([`may_publish`]): a gap after the
/// last, in working hours. When a part is due but may not go yet, the publisher waits until then
/// rather than looking again every minute.
///
/// | now   | last published | may publish from              |
/// | ----- | -------------- | ----------------------------- |
/// | 12:00 | none           | 12:00                         |
/// | 12:00 | 11:55          | 12:05                         |
/// | 22:00 | 21:55          | 9:00 the next day             |
/// | 07:00 | none           | 9:00 the same day             |
/// | 20:55 | 20:50          | 9:00 the next day, not 21:00  |
pub fn next_allowed<Tz: TimeZone>(now: i64, last_published: Option<i64>, zone: &Tz) -> i64 {
    let after = last_published.map_or(now, |last| (last + MIN_GAP).max(now));
    if in_hours(after, zone) {
        return after;
    }
    next_opening(after, zone)
}

// Whether `at` (milliseconds) falls in working hours in `zone`.
fn in_hours<Tz: TimeZone>(at: i64, zone: &Tz) -> bool {
    local(at, zone).is_some_and(|time| (OPENS..CLOSES).contains(&time.hour()))
}

fn local<Tz: TimeZone>(at: i64, zone: &Tz) -> Option<DateTime<Tz>> {
    DateTime::from_timestamp_millis(at).map(|utc| utc.with_timezone(zone))
}

// When working hours next open after `at`, a time outside them: 9:00 the same day before it,
// 9:00 the next day after closing.
fn next_opening<Tz: TimeZone>(at: i64, zone: &Tz) -> i64 {
    let Some(local) = local(at, zone) else {
        return at;
    };
    let today = local.date_naive();
    let day = if local.hour() < OPENS {
        today
    } else {
        today + Days::new(1)
    };
    let opening = day.and_time(NaiveTime::from_hms_opt(OPENS, 0, 0).unwrap_or_default());
    zone.from_local_datetime(&opening)
        .earliest()
        .map_or(at, |time| time.timestamp_millis())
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

    #[test]
    fn spaces_the_first_comment_after_now() {
        assert_eq!(due(None, at(10, 12, 0), 0.0, &zone()), at(10, 12, 10));
        assert_eq!(due(None, at(10, 12, 0), 1.0, &zone()), at(10, 12, 20));
        assert_eq!(due(None, at(10, 12, 0), 0.5, &zone()), at(10, 12, 15));
    }

    #[test]
    fn spaces_the_next_comment_after_the_queue() {
        let queued = Some(at(10, 14, 0));

        assert_eq!(due(queued, at(10, 12, 0), 0.0, &zone()), at(10, 14, 10));
    }

    #[test]
    fn does_not_space_after_an_overdue_comment() {
        let overdue = Some(at(10, 11, 0));

        assert_eq!(due(overdue, at(10, 12, 0), 0.0, &zone()), at(10, 12, 10));
    }

    #[test]
    fn keeps_an_out_of_range_random_within_the_gaps() {
        assert_eq!(due(None, at(10, 12, 0), -1.0, &zone()), at(10, 12, 10));
        assert_eq!(due(None, at(10, 12, 0), 2.0, &zone()), at(10, 12, 20));
    }

    #[test]
    fn moves_a_comment_due_after_closing_to_the_next_morning() {
        assert_eq!(due(None, at(10, 20, 55), 0.5, &zone()), at(11, 9, 5));
        assert_eq!(due(None, at(10, 23, 0), 1.0, &zone()), at(11, 9, 10));
    }

    #[test]
    fn moves_a_comment_due_before_opening_to_the_same_morning() {
        assert_eq!(due(None, at(10, 8, 0), 0.0, &zone()), at(10, 9, 0));
        assert_eq!(due(None, at(10, 2, 0), 0.5, &zone()), at(10, 9, 5));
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
                0.0,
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
        assert_eq!(queue.slot(at(10, 12, 0), Some(3)), at(12, 9, 0));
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
    fn moves_to_the_next_day_once_todays_hours_are_over() {
        let queue = Queue {
            latest: vec![(at(10, 0, 0), at(10, 20, 55))],
            used: Vec::new(),
        };

        assert_eq!(queue.slot(at(10, 12, 0), Some(3)), at(11, 9, 0));
    }

    #[test]
    fn publishes_only_in_working_hours() {
        assert!(!may_publish(at(10, 8, 59), None, &zone()));
        assert!(may_publish(at(10, 9, 0), None, &zone()));
        assert!(may_publish(at(10, 20, 59), None, &zone()));
        assert!(!may_publish(at(10, 21, 0), None, &zone()));
    }

    #[test]
    fn waits_for_the_gap_and_working_hours() {
        let next = |now, last| next_allowed(now, last, &zone());

        assert_eq!(next(at(10, 12, 0), None), at(10, 12, 0));
        assert_eq!(next(at(10, 12, 0), Some(at(10, 11, 55))), at(10, 12, 5));
        assert_eq!(next(at(10, 22, 0), Some(at(10, 21, 55))), at(11, 9, 0));
        assert_eq!(next(at(10, 7, 0), None), at(10, 9, 0));
        assert_eq!(next(at(10, 20, 55), Some(at(10, 20, 50))), at(11, 9, 0));
    }

    #[test]
    fn publishes_a_gap_after_the_last_comment() {
        assert!(!may_publish(at(10, 12, 0), Some(at(10, 11, 51)), &zone()));
        assert!(may_publish(at(10, 12, 0), Some(at(10, 11, 50)), &zone()));
    }
}
