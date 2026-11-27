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
use crate::remote::stages::{StageCoverage, StageMoveCount};
use crate::remote::{Remote, query};
use crate::state::Error;

/// How the member's own leads' activities fared, how their list stood, and how many moved from
/// each stage to each other, since a moment (`GET /analytics/engagement`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngagementFacts {
    pub collected: Vec<Collected>,
    pub standings: Vec<Standing>,
    /// The leads by the stage each was in at the moment and the one it is in now; none from an
    /// API that sends no stages yet (`default`).
    #[serde(default)]
    pub stage_moves: Vec<StageMoveCount>,
}

/// The org's runs that planned by tier, their checks counted, and each stage's leads with how many
/// of them were checked (`GET /analytics/coverage`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageFacts {
    pub run_budget_cents: u32,
    pub runs: Vec<Run>,
    pub checks: Vec<Checks>,
    /// None from an API that counts no stages yet (`default`).
    #[serde(default)]
    pub stages: Vec<StageCoverage>,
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
    /// Reads how the member's own leads' activities fared since `since`, how the list stood, and
    /// how its leads moved between stages.
    pub async fn read_engagement_facts(&self, since: i64) -> Result<EngagementFacts, Error> {
        let path = query(
            "/analytics/engagement",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

    /// Reads the org's runs since `since` that planned by tier, and their checks.
    pub async fn read_coverage_facts(&self, since: i64) -> Result<CoverageFacts, Error> {
        let path = query(
            "/analytics/coverage",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

    /// Reads what the org's runs since `since` spent, and its members' research.
    pub async fn read_usage_facts(&self, since: i64) -> Result<UsageFacts, Error> {
        let path = query(
            "/analytics/usage",
            &[("since", Some(since.max(0).to_string()))],
        );
        self.get(&path).await
    }

    /// Reads what checking the org's leads cost and brought since `since`, by lead and local day.
    pub async fn read_cost_facts(&self, since: i64) -> Result<CostFacts, Error> {
        self.get(&query(
            "/analytics/costs",
            &[
                ("since", Some(since.max(0).to_string())),
                ("offset", Some(read_offset_minutes().to_string())),
            ],
        ))
        .await
    }
}

/// Reads this desktop's time zone now, in minutes from UTC: Cairo in summer, 180.
fn read_offset_minutes() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}
