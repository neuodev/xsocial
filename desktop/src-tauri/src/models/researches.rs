//! The research the agent ran on LinkedIn profiles (src/research.rs): what each asked for and
//! what Apify charged, for the usage chart (src/budget.rs). What a research fetched is handed to
//! the agent and never stored.

use serde::Deserialize;

/// One research, as kept.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Research {
    /// "https://www.linkedin.com/in/jane-doe".
    pub profile_url: String,
    /// Whether it asked for the profile's details.
    pub details: bool,
    /// At most how many posts and comments it asked for; 0 for none.
    pub posts: u32,
    pub comments: u32,
    /// The items Apify returned (and billed) across its actor runs.
    pub returned: u32,
    /// What Apify charged across them, in US dollars; `None` when it said nothing for any.
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}
