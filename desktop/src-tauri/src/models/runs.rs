//! Monitor runs: one pass over every lead, at a schedule slot or on demand.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::priority::Tiers;

// What started a run, and where it is, shared with the API (packages/core).
pub use xsocial_core::runs::{Status, Trigger};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub trigger: Trigger,
    /// The schedule slot it covers, as local wall-clock time ("2026-10-10T08:00"); `None` for a
    /// manual run.
    pub slot: Option<String>,
    pub status: Status,
    /// How many leads it set out to check: every lead on the list when it started. It checks
    /// them in order until its budget is spent, so those it did not reach are this less its
    /// scrapes of posts. `None` for the runs before runs checked leads one by one.
    pub planned: Option<i64>,
    /// Those leads by the tier each was in (src/priority.rs), adding up to `planned`; `None` for
    /// the runs before runs recorded it.
    pub planned_tiers: Option<Tiers>,
    pub started_at: i64,
    /// When its desktop was last heard from by the API: its start, a report, or the hold it
    /// sends every minute while it runs. A run under way not heard from for minutes is stuck on a
    /// computer that slept or quit (Runs shows it so, with "End run"). `None` for a run this
    /// device kept before the cloud (backup.rs), or from an API before 1.4.0.
    #[serde(default)]
    pub heard_at: Option<i64>,
    pub finished_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_text_that_is_no_enum_value() {
        use rusqlite::types::{FromSql, ValueRef};

        assert!(Trigger::column_result(ValueRef::Text(b"cron")).is_err());
        assert!(Status::column_result(ValueRef::Text(b"done")).is_err());
    }

    #[test]
    fn sends_enums_to_the_window_as_kebab_case_text() {
        assert_eq!(
            serde_json::to_string(&Status::Succeeded).unwrap(),
            r#""succeeded""#
        );
    }
}
