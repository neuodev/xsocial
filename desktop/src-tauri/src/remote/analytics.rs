//! The org's analytics facts, on the API (api/src/analytics.rs): the rows each of the desktop's
//! charts is drawn from (analytics/, coverage.rs, budget.rs), which stay pure on the desktop, in
//! its own time zone.

use chrono::Local;
use serde::Deserialize;

use crate::remote::{Remote, query};
use crate::state::Error;

/// What checking the org's leads cost, by lead and day (`GET /analytics/costs`).
#[derive(Debug, Deserialize)]
pub struct CostFacts {
    pub charges: Vec<DayCharge>,
}

/// What checking one lead cost on one day: "2026-10-21", in the desktop's time zone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCharge {
    pub lead_id: String,
    pub day: String,
    pub usd: f64,
    /// The checks Apify gave a cost for.
    pub checks: i64,
}

impl Remote {
    /// What checking the org's leads cost and brought since `since`, by lead and local day.
    pub async fn costs(&self, since: i64) -> Result<CostFacts, Error> {
        self.get(&query(
            "/analytics/costs",
            &[
                ("since", Some(since.max(0).to_string())),
                ("offset", Some(offset_minutes().to_string())),
            ],
        ))
        .await
    }
}

/// This desktop's time zone now, in minutes from UTC: Cairo in summer, 180.
fn offset_minutes() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}
