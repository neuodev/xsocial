//! When the monitor runs: at 8am and 1pm local time, every day. Pure rules, no clock and no
//! database, so each case below is a test; src/scheduler.rs applies them every minute.
//!
//! A slot is due once its time has passed and no run has succeeded for it. Missed slots are
//! not replayed one by one: after the computer was asleep or off, only the latest slot that has
//! passed runs, as soon as it is back. A failed attempt is retried a few times, a while apart,
//! since the usual cause (no network right after waking) passes.

use chrono::{DateTime, Days, Local, NaiveDateTime, NaiveTime, TimeZone};

use crate::models::runs::{Run, Status};

/// The times of day the monitor runs, local time.
pub const TIMES: [(u32, u32); 2] = [(8, 0), (13, 0)];

// How often a slot is attempted, and how long apart: shared with the API, which holds to them
// when a desktop starts a slot's run (packages/core).
pub use xsocial_core::runs::{MAX_ATTEMPTS, RETRY_AFTER_MS};

/// How slots are written in `runs.slot`: local wall-clock time, "2026-10-10T08:00".
const SLOT_FORMAT: &str = "%Y-%m-%dT%H:%M";

/// A slot's name, as stored on its runs: "2026-10-10T08:00".
pub fn slot_name(slot: NaiveDateTime) -> String {
    slot.format(SLOT_FORMAT).to_string()
}

/// The latest slot at or before `now`, in local wall-clock time. At 07:59 that is yesterday's
/// 13:00; at 08:00 and until 12:59, today's 08:00; from 13:00, today's 13:00.
pub fn latest_slot(now: NaiveDateTime) -> NaiveDateTime {
    let today = now.date();
    let yesterday = today - Days::new(1);
    [yesterday, today]
        .into_iter()
        .flat_map(|day| TIMES.map(|(hour, minute)| day.and_time(time(hour, minute))))
        .filter(|slot| *slot <= now)
        .max()
        // Unreachable: yesterday's slots are always before now.
        .unwrap_or(now)
}

/// The next slot after `now`, in local wall-clock time: what the window shows as "next run".
/// At 08:00 exactly, 13:00 the same day; at 13:00 or later, 08:00 the next day.
pub fn next_slot(now: NaiveDateTime) -> NaiveDateTime {
    let today = now.date();
    let tomorrow = today + Days::new(1);
    [today, tomorrow]
        .into_iter()
        .flat_map(|day| TIMES.map(|(hour, minute)| day.and_time(time(hour, minute))))
        .find(|slot| *slot > now)
        // Unreachable: tomorrow's slots are always after now.
        .unwrap_or(now)
}

fn time(hour: u32, minute: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or_default()
}

/// Whether a slot should be attempted now, given the runs it already has (oldest first) and the
/// time in milliseconds. Due when:
///
/// - no run of it has succeeded or partly succeeded (a partial run collected what it could;
///   running again would mostly repeat it),
/// - none is in progress,
/// - it has been attempted fewer than [`MAX_ATTEMPTS`] times,
/// - and the last attempt, if any, started at least [`RETRY_AFTER_MS`] ago.
pub fn is_due(runs: &[Run], now_ms: i64) -> bool {
    let done = runs.iter().any(|run| {
        matches!(
            run.status,
            Status::Succeeded | Status::Partial | Status::Running
        )
    });
    if done || runs.len() >= MAX_ATTEMPTS {
        return false;
    }
    match runs.last() {
        Some(last) => now_ms - last.started_at >= RETRY_AFTER_MS,
        None => true,
    }
}

/// Whether the automatic runs cover a slot, by when they were last turned on (`on_since`, in
/// milliseconds; `None` while they are off). A slot that passed while they were off is skipped,
/// not run once they are back on: turning them off means no runs in that time.
///
/// | on since                         | slot           | covered                      |
/// | -------------------------------- | -------------- | ---------------------------- |
/// | off                              | any            | no                           |
/// | 0 (never turned off)             | today 08:00    | yes                          |
/// | today 09:30 (turned back on)     | today 08:00    | no, it passed while off      |
/// | today 09:30                      | today 13:00    | yes                          |
/// | today 08:00 exactly              | today 08:00    | yes                          |
pub fn covers(on_since: Option<i64>, slot_ms: i64) -> bool {
    on_since.is_some_and(|since| slot_ms >= since)
}

/// A local wall-clock time as milliseconds since the epoch, for showing "next run" in the
/// window. On the night clocks go forward, a time that does not exist (02:30) has no instant;
/// it is taken as the first moment after the gap. `None` only if no instant fits at all.
pub fn to_epoch_ms(local: NaiveDateTime) -> Option<i64> {
    let instant: DateTime<Local> = Local.from_local_datetime(&local).earliest().or_else(|| {
        Local
            .from_local_datetime(&(local + chrono::Duration::hours(1)))
            .earliest()
    })?;
    Some(instant.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::runs::Trigger;
    use chrono::NaiveDate;

    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 10, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    fn attempt(status: Status, started_at: i64) -> Run {
        Run {
            id: "run".to_string(),
            trigger: Trigger::Scheduled,
            slot: Some("2026-10-10T08:00".to_string()),
            status,
            planned: None,
            planned_tiers: None,
            started_at,
            heard_at: Some(started_at),
            finished_at: None,
        }
    }

    const MINUTE: i64 = 60 * 1000;

    #[test]
    fn covers_only_the_slots_from_when_automatic_runs_were_turned_on() {
        let eight = 8 * 60 * MINUTE;
        let half_past_nine = eight + 90 * MINUTE;
        let one = 13 * 60 * MINUTE;

        assert!(!covers(None, eight));
        assert!(covers(Some(0), eight));
        assert!(!covers(Some(half_past_nine), eight));
        assert!(covers(Some(half_past_nine), one));
        assert!(covers(Some(eight), eight));
    }

    #[test]
    fn finds_the_latest_slot_that_has_passed() {
        assert_eq!(latest_slot(at(10, 7, 59)), at(9, 13, 0));
        assert_eq!(latest_slot(at(10, 8, 0)), at(10, 8, 0));
        assert_eq!(latest_slot(at(10, 12, 59)), at(10, 8, 0));
        assert_eq!(latest_slot(at(10, 13, 0)), at(10, 13, 0));
        assert_eq!(latest_slot(at(10, 23, 30)), at(10, 13, 0));
    }

    #[test]
    fn finds_the_next_slot() {
        assert_eq!(next_slot(at(10, 7, 59)), at(10, 8, 0));
        assert_eq!(next_slot(at(10, 8, 0)), at(10, 13, 0));
        assert_eq!(next_slot(at(10, 13, 0)), at(11, 8, 0));
        assert_eq!(
            next_slot(at(31, 23, 0)),
            NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(8, 0, 0)
                .unwrap()
        );
    }

    #[test]
    fn names_slots_by_their_local_time() {
        assert_eq!(slot_name(at(10, 8, 0)), "2026-10-10T08:00");
    }

    #[test]
    fn a_slot_nobody_has_tried_is_due() {
        assert!(is_due(&[], 0));
    }

    #[test]
    fn a_slot_that_succeeded_or_partly_succeeded_is_done() {
        assert!(!is_due(&[attempt(Status::Succeeded, 0)], 60 * MINUTE));
        assert!(!is_due(&[attempt(Status::Partial, 0)], 60 * MINUTE));
        assert!(!is_due(
            &[attempt(Status::Failed, 0), attempt(Status::Succeeded, 0)],
            60 * MINUTE
        ));
    }

    #[test]
    fn a_slot_in_progress_is_not_started_again() {
        assert!(!is_due(&[attempt(Status::Running, 0)], 60 * MINUTE));
    }

    #[test]
    fn a_failed_slot_is_retried_after_a_while() {
        let failed = [attempt(Status::Failed, 0)];

        assert!(!is_due(&failed, 14 * MINUTE));
        assert!(is_due(&failed, 15 * MINUTE));
    }

    #[test]
    fn a_slot_that_keeps_failing_is_given_up() {
        let failed = [
            attempt(Status::Failed, 0),
            attempt(Status::Failed, 20 * MINUTE),
            attempt(Status::Failed, 40 * MINUTE),
        ];

        assert!(!is_due(&failed, 24 * 60 * MINUTE));
    }

    #[test]
    fn converts_local_times_to_instants() {
        let ms = to_epoch_ms(at(10, 8, 0)).unwrap();
        let back = DateTime::from_timestamp_millis(ms)
            .unwrap()
            .with_timezone(&Local);

        assert_eq!(back.naive_local(), at(10, 8, 0));
    }
}
