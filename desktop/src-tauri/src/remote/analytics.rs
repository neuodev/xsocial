//! The org's analytics facts, on the API (api/src/analytics.rs): the rows each of the desktop's
//! charts is drawn from (analytics/, coverage.rs, budget.rs), which stay pure on the desktop, in
//! its own time zone.

use chrono::Local;
use serde::Deserialize;

use crate::coverage::Checks;
use crate::models::activities::Collected;
use crate::models::leads::Standing;
use crate::models::lookups::Lookup;
use crate::models::researches::Research;
use crate::models::runs::Run;
use crate::remote::{Remote, query};
use crate::state::Error;

/// How the member's own leads' activities fared, and how their list stood, since a moment
/// (`GET /analytics/engagement`).
#[derive(Debug, Deserialize)]
pub struct EngagementFacts {
    pub collected: Vec<Collected>,
    pub standings: Vec<Standing>,
}

/// The org's runs that planned by tier, and their checks counted (`GET /analytics/coverage`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageFacts {
    pub run_budget_cents: u32,
    pub runs: Vec<Run>,
    pub checks: Vec<Checks>,
}

/// What each of the org's runs spent, its members' research, and the companies they looked up
/// (`GET /analytics/usage`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageFacts {
    pub run_budget_cents: u32,
    pub runs: Vec<Spent>,
    pub researches: Vec<Research>,
    pub lookups: Vec<Lookup>,
}

/// What one run spent on Apify, in US dollars.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    pub run_id: String,
    pub started_at: i64,
    pub spent_usd: f64,
}

/// What checking the org's leads cost and brought, by lead and day (`GET /analytics/costs`).
#[derive(Debug, Deserialize)]
pub struct CostFacts {
    pub charges: Vec<DayCharge>,
    pub posted: Vec<LeadDay>,
    pub responded: Vec<LeadDay>,
}

/// How many times one lead did something on one day: posted, or answered a member's comment.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadDay {
    pub lead_id: String,
    pub day: String,
    pub count: i64,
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
    /// How the member's own leads' activities fared since `since`, and how the list stood.
    pub async fn engagement(&self, since: i64) -> Result<EngagementFacts, Error> {
        let path = query(
            "/analytics/engagement",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

    /// The org's runs since `since` that planned by tier, and their checks.
    pub async fn coverage(&self, since: i64) -> Result<CoverageFacts, Error> {
        let path = query(
            "/analytics/coverage",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

    /// What the org's runs since `since` spent, and its members' research.
    pub async fn usage(&self, since: i64) -> Result<UsageFacts, Error> {
        let path = query(
            "/analytics/usage",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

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
