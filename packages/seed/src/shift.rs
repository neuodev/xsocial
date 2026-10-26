//! The data's times, moved to now: an export is read once and loaded for months after, and an
//! app whose latest activity is weeks old looks dead (an empty review, a feed of old posts, a
//! queue all past). Every time in it moves by the same amount, how long ago it was exported, so
//! it reads as if the export were just now: what was a day old is a day old.
//!
//! A time is a column named as the API names its times (`created_at`, `snoozed_until`,
//! `auto_run_since`) holding milliseconds since 1970 after 2001 ([`EPOCH_FLOOR`]): `0`, "always",
//! and a null stay as they are.

use serde_json::Value;

use crate::scrub::Row;

/// The earliest a time can be, in milliseconds: 2001-09-09. Smaller numbers in a time's column
/// mean something else: `auto_run_since = 0` is "since always".
const EPOCH_FLOOR: i64 = 1_000_000_000_000;

/// How the API's times end their names.
const ENDINGS: [&str; 3] = ["_at", "_until", "_since"];

/// `row` with each of its times moved by `by` milliseconds. Moved by a week (604,800,000):
/// `{ "created_at": 1793000000000, "auto_run_since": 0, "count": 3 }` → `{ "created_at":
/// 1793604800000, "auto_run_since": 0, "count": 3 }`.
pub fn shifted(mut row: Row, by: i64) -> Row {
    for (column, value) in row.iter_mut() {
        let Some(time) = value.as_i64() else {
            continue;
        };
        let names_a_time = ENDINGS.iter().any(|ending| column.ends_with(ending));
        if names_a_time && time >= EPOCH_FLOOR {
            *value = Value::from(time + by);
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WEEK: i64 = 7 * 24 * 60 * 60 * 1000;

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

        assert_eq!(moved["created_at"], 1_793_000_000_000_i64 + WEEK);
        assert_eq!(moved["snoozed_until"], 1_793_100_000_000_i64 + WEEK);
        assert_eq!(moved["auto_run_since"], 1_792_000_000_000_i64 + WEEK);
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
        assert_eq!(moved["slot"], "2026-10-25 08:00");
    }
}
