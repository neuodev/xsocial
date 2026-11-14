//! The companies looked up on HarvestAPI (src/companies.rs), each time, with what Apify charged:
//! for the usage chart (src/budget.rs), beside the research. What a look-up found is kept on the
//! company itself (models/companies.rs).

use serde::Deserialize;

/// One look-up, as the API keeps it (api/src/models/lookups.rs).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    /// The company's page: "https://www.linkedin.com/company/neuodev".
    pub linkedin_url: String,
    /// What Apify charged for it, in US dollars.
    pub cost_usd: f64,
    pub created_at: i64,
}
