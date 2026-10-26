//! The data's times, moved to now: an export is read once and loaded for months after, and an
//! app whose latest activity is weeks old looks dead (an empty review, a feed of old posts, a
//! queue all past). Every time in it moves by the same amount, how long ago it was exported, so
//! it reads as if the export were just now: what was a day old is a day old.
//!
//! A time is a column named as the API names its times (`created_at`, `snoozed_until`,
//! `auto_run_since`) holding milliseconds since 1970 after 2001 ([`EPOCH_FLOOR`]): `0`, "always",
//! and a null stay as they are.
//!
//! A day is a column named as the API names its days (`due_on`, `start_on`, `target_on`) holding
//! one, "2026-10-28": it moves by whole days, from the export's day to today, so what was due two
//! days after the export is due two days from today. Any other text stays (`based_on`, an id).

use chrono::{NaiveDate, TimeDelta};
use serde_json::Value;

use crate::scrub::Row;

/// The earliest a time can be, in milliseconds: 2001-09-09. Smaller numbers in a time's column
/// mean something else: `auto_run_since = 0` is "since always".
const EPOCH_FLOOR: i64 = 1_000_000_000_000;

/// How the API's times end their names.
const ENDINGS: [&str; 3] = ["_at", "_until", "_since"];

/// How the API's days end their names.
const DAY_ENDING: &str = "_on";

/// A day, in milliseconds.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// How far the data moves: its times by how long ago it was exported, its days by how many days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    /// Milliseconds added to each time: now − when it was exported.
    pub by: i64,
    /// Whole days added to each day: today − the export's day, both in UTC.
    pub days: i64,
}

impl Shift {
    /// The shift from `exported_at` to `now`, both milliseconds since 1970. Exported 2026-10-26 at
    /// 15:11 UTC (1793027506180), loaded 2026-11-02 at 09:00 UTC (1793610000000): `by` =
    /// 1793610000000 − 1793027506180 = 582493820 ms (6 days 17 h 48 min); `days` = 7, from
    /// 26 October to 2 November, whatever the hours.
    pub fn between(exported_at: i64, now: i64) -> Self {
        Self {
            by: now - exported_at,
            days: now.div_euclid(DAY) - exported_at.div_euclid(DAY),
        }
    }
}

/// `row` with each of its times and days moved by `shift`. Moved by a week (604,800,000 ms, 7
/// days): `{ "created_at": 1793000000000, "due_on": "2026-10-28", "auto_run_since": 0 }` → `{
/// "created_at": 1793604800000, "due_on": "2026-11-04", "auto_run_since": 0 }`.
pub fn shifted(mut row: Row, shift: Shift) -> Row {
    for (column, value) in row.iter_mut() {
        let moved = match value {
            Value::Number(_) => moved_time(column, value.as_i64(), shift.by).map(Value::from),
            Value::String(text) => moved_day(column, text, shift.days).map(Value::from),
            _ => None,
        };
        if let Some(moved) = moved {
            *value = moved;
        }
    }
    row
}

/// `time` moved by `by` milliseconds when `column` names a time and it is one; `None` to leave
/// it: ("created_at", 1793000000000, 5) → 1793000000005; ("auto_run_since", 0, 5) → None.
fn moved_time(column: &str, time: Option<i64>, by: i64) -> Option<i64> {
    let time = time?;
    let names_a_time = ENDINGS.iter().any(|ending| column.ends_with(ending));
    (names_a_time && time >= EPOCH_FLOOR).then_some(time + by)
}

/// `text` moved by `days` when `column` names a day and `text` is one, written as the API writes
/// days; `None` to leave it: ("due_on", "2026-10-28", 7) → "2026-11-04"; ("due_on",
/// "2026-02-27", 2) → "2026-03-01"; ("based_on", "1465764d-…", 7) → None.
fn moved_day(column: &str, text: &str, days: i64) -> Option<String> {
    if !column.ends_with(DAY_ENDING) {
        return None;
    }
    // Only a day written exactly as "2026-10-28" moves: chrono reads a few other forms too,
    // which the API never writes.
    let day: NaiveDate = text.parse().ok()?;
    if day.to_string() != text {
        return None;
    }
    let moved = day.checked_add_signed(TimeDelta::try_days(days)?)?;
    Some(moved.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WEEK: Shift = Shift {
        by: 7 * DAY,
        days: 7,
    };

    fn row(value: Value) -> Row {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn moves_each_time_by_the_same_amount() {
        let moved = shifted(
            row(json!({
                "created_at": 1_793_000_000_000_i64,
                "snoozed_until": 1_793_100_000_000_i64,
                "auto_run_since": 1_792_000_000_000_i64,
            })),
            WEEK,
        );

        assert_eq!(moved["created_at"], 1_793_000_000_000_i64 + WEEK.by);
        assert_eq!(moved["snoozed_until"], 1_793_100_000_000_i64 + WEEK.by);
        assert_eq!(moved["auto_run_since"], 1_792_000_000_000_i64 + WEEK.by);
    }

    #[test]
    fn moves_each_day_by_whole_days() {
        let moved = shifted(
            row(json!({
                "due_on": "2026-10-28",
                "start_on": "2026-12-29",
                "target_on": "2028-02-25",
            })),
            WEEK,
        );

        assert_eq!(moved["due_on"], "2026-11-04");
        assert_eq!(moved["start_on"], "2027-01-05", "into the next year");
        assert_eq!(moved["target_on"], "2028-03-03", "past a 29 February");
    }

    #[test]
    fn leaves_what_is_no_time() {
        let moved = shifted(
            row(json!({
                "auto_run_since": 0,
                "settled_at": null,
                "reaction_count": 1_793_000_000_000_i64,
                "cost_usd": 0.002,
                "slot": "2026-10-25 08:00",
                "due_on": null,
                "based_on": "1465764d-809c-4707-8364-8e548a1ef17f",
                "start_on": "+2026-10-28",
            })),
            WEEK,
        );

        assert_eq!(moved["auto_run_since"], 0, "since always");
        assert_eq!(moved["settled_at"], Value::Null);
        assert_eq!(
            moved["reaction_count"], 1_793_000_000_000_i64,
            "not named a time"
        );
        assert_eq!(moved["cost_usd"], 0.002);
        assert_eq!(moved["slot"], "2026-10-25 08:00", "not named a day");
        assert_eq!(moved["due_on"], Value::Null);
        assert_eq!(moved["based_on"], "1465764d-809c-4707-8364-8e548a1ef17f");
        assert_eq!(moved["start_on"], "+2026-10-28", "not written as a day");
    }

    #[test]
    fn shifts_days_from_the_exports_day_to_today() {
        let exported = 1_793_027_506_180; // 2026-10-26 15:11 UTC
        let shift = Shift::between(exported, 1_793_610_000_000); // 2026-11-02 09:00 UTC

        assert_eq!(shift.by, 582_493_820);
        assert_eq!(shift.days, 7, "fewer than 7 × 24 hours, 7 days on");
        assert_eq!(Shift::between(exported, exported).days, 0);
    }
}
