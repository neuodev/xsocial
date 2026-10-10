//! When an approved comment is published. Comments go out one at a time, a random gap apart and
//! only in working hours, so approving ten at once does not post ten in a minute, or at 3am,
//! which reads as a bot. "Post now" skips the queue, not the working hours.
//!
//! The rules are pure: the randomness comes in as a number and the time zone as a value, so
//! they are tested without chance and the same on every computer. The app passes `Local`.

use chrono::{DateTime, Days, NaiveTime, TimeZone, Timelike};
use uuid::Uuid;

const MINUTE: i64 = 60 * 1000;

/// The shortest gap between two published comments.
pub const MIN_GAP: i64 = 20 * MINUTE;

/// The longest gap between two published comments.
pub const MAX_GAP: i64 = 90 * MINUTE;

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
/// | none          | 12:00 | 0      | 12:20                                  |
/// | none          | 12:00 | 1      | 13:30                                  |
/// | none          | 12:00 | 0.5    | 12:55                                  |
/// | 14:00         | 12:00 | 0      | 14:20, after the queue                 |
/// | 11:00 (late)  | 12:00 | 0      | 12:20, after now                       |
/// | none          | 20:30 | 0.5    | 9:35 the next day, not 21:25           |
/// | none          | 08:00 | 0      | 9:00 the same day, not 8:20            |
/// | none          | 23:00 | 1      | 10:10 the next day                     |
pub fn due<Tz: TimeZone>(latest_queued: Option<i64>, now: i64, random: f64, zone: &Tz) -> i64 {
    let after = latest_queued.map_or(now, |latest| latest.max(now));
    let spread = ((MAX_GAP - MIN_GAP) as f64 * random.clamp(0.0, 1.0)).round() as i64;
    let due = after + MIN_GAP + spread;
    if in_hours(due, zone) {
        return due;
    }
    next_opening(due, zone) + spread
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
/// | 12:00 | 11:41          | no, 19 minutes is too soon    |
/// | 12:00 | 11:40          | yes                           |
pub fn may_publish<Tz: TimeZone>(now: i64, last_published: Option<i64>, zone: &Tz) -> bool {
    in_hours(now, zone) && last_published.is_none_or(|last| now - last >= MIN_GAP)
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

/// A random number from 0 to 1, from the operating system's randomness (through a random
/// UUID, which the app already depends on, rather than adding a crate for one number).
pub fn random() -> f64 {
    let bits = Uuid::new_v4().as_u64_pair().0;
    bits as f64 / u64::MAX as f64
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
        assert_eq!(due(None, at(10, 12, 0), 0.0, &zone()), at(10, 12, 20));
        assert_eq!(due(None, at(10, 12, 0), 1.0, &zone()), at(10, 13, 30));
        assert_eq!(due(None, at(10, 12, 0), 0.5, &zone()), at(10, 12, 55));
    }

    #[test]
    fn spaces_the_next_comment_after_the_queue() {
        let queued = Some(at(10, 14, 0));

        assert_eq!(due(queued, at(10, 12, 0), 0.0, &zone()), at(10, 14, 20));
    }

    #[test]
    fn does_not_space_after_an_overdue_comment() {
        let overdue = Some(at(10, 11, 0));

        assert_eq!(due(overdue, at(10, 12, 0), 0.0, &zone()), at(10, 12, 20));
    }

    #[test]
    fn keeps_an_out_of_range_random_within_the_gaps() {
        assert_eq!(due(None, at(10, 12, 0), -1.0, &zone()), at(10, 12, 20));
        assert_eq!(due(None, at(10, 12, 0), 2.0, &zone()), at(10, 13, 30));
    }

    #[test]
    fn moves_a_comment_due_after_closing_to_the_next_morning() {
        assert_eq!(due(None, at(10, 20, 30), 0.5, &zone()), at(11, 9, 35));
        assert_eq!(due(None, at(10, 23, 0), 1.0, &zone()), at(11, 10, 10));
    }

    #[test]
    fn moves_a_comment_due_before_opening_to_the_same_morning() {
        assert_eq!(due(None, at(10, 8, 0), 0.0, &zone()), at(10, 9, 0));
        assert_eq!(due(None, at(10, 2, 0), 0.5, &zone()), at(10, 9, 35));
    }

    #[test]
    fn publishes_only_in_working_hours() {
        assert!(!may_publish(at(10, 8, 59), None, &zone()));
        assert!(may_publish(at(10, 9, 0), None, &zone()));
        assert!(may_publish(at(10, 20, 59), None, &zone()));
        assert!(!may_publish(at(10, 21, 0), None, &zone()));
    }

    #[test]
    fn publishes_a_gap_after_the_last_comment() {
        assert!(!may_publish(at(10, 12, 0), Some(at(10, 11, 41)), &zone()));
        assert!(may_publish(at(10, 12, 0), Some(at(10, 11, 40)), &zone()));
    }

    #[test]
    fn draws_from_zero_to_one() {
        let draws: Vec<f64> = (0..100).map(|_| random()).collect();

        assert!(draws.iter().all(|draw| (0.0..=1.0).contains(draw)));
        assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
