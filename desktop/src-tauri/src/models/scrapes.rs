//! Scrapes: one Apify actor run within a monitor run, for one lead and one source of activity.
//! A run over three leads has six (posts and comments for each).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::priority::Tier;

// A scrape's source and status, shared with the API (packages/core).
pub use xsocial_core::scrapes::{Source, Status};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scrape {
    pub id: String,
    pub run_id: String,
    pub lead_id: String,
    pub source: Source,
    pub status: Status,
    /// The actor run on Apify, to look it up in the Apify console; `None` until it has started.
    pub apify_run_id: Option<String>,
    /// Items inside the 72-hour window, and how many of those were new; set on success.
    pub found: Option<i64>,
    pub added: Option<i64>,
    /// Why it failed; set on failure.
    pub error: Option<String>,
    /// What Apify charged for it, in US dollars, once it said; `None` for the scrapes of a run
    /// shared by every lead, whose cost is on the run's usage.
    pub cost_usd: Option<f64>,
    /// The tier the lead was in when a run checked it (src/priority.rs); `None` for the scrapes
    /// before runs recorded it.
    pub tier: Option<Tier>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}
