//! The companies the org follows, one per LinkedIn company page, as the API keeps them
//! (api/src/companies.rs): what HarvestAPI told of each, who it is assigned to, its tags and how
//! many of the org's leads work there. Read from the API (remote/companies.rs), sent on as they
//! are to the window, MCP and the extension.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::leads::Lead;

// The one form a company page is stored in, shared with the API (packages/core).
pub use xsocial_core::companies::canonical_url;

/// A company.
///
/// ```json
/// { "id": "…", "linkedinUrl": "https://www.linkedin.com/company/neuodev", "linkedinId": "76543210",
///   "name": "Neuodev", "industries": ["Software Development"], "employeeRange": "11-50", …,
///   "assigneeId": "…", "lookedUpAt": 1767225600000, "leadCount": 3, "tagIds": ["…"], … }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Company {
    pub id: String,
    /// Always canonical: see [`canonical_url`].
    pub linkedin_url: String,
    /// LinkedIn's numeric id of it, once HarvestAPI gave it.
    pub linkedin_id: Option<String>,
    /// Null until the page it was added from, or HarvestAPI, names it.
    pub name: Option<String>,
    /// The one line under its name.
    pub tagline: Option<String>,
    /// Its "About".
    pub description: Option<String>,
    pub website: Option<String>,
    /// Its logo on LinkedIn's servers; the link may expire.
    pub logo_url: Option<String>,
    pub industries: Vec<String>,
    pub specialities: Vec<String>,
    /// How many members LinkedIn counts as working there.
    pub employee_count: Option<i64>,
    /// The size it declares: "51-200".
    pub employee_range: Option<String>,
    pub follower_count: Option<i64>,
    pub founded_year: Option<i64>,
    /// "Redmond, Washington, US".
    pub headquarters: Option<String>,
    /// "Privately Held", "Public Company", …
    pub company_type: Option<String>,
    pub phone: Option<String>,
    /// The member it is assigned to (a user id); null while no one is.
    pub assignee_id: Option<String>,
    /// The member who added it.
    pub created_by: String,
    /// When HarvestAPI last told of it; null while it is still being looked up.
    pub looked_up_at: Option<i64>,
    /// How many of the org's leads (on the list or archived) work there.
    pub lead_count: i64,
    /// The org's company tags it has, by id, in no order.
    pub tag_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of the org's companies, the latest added first: `total` matching across every page,
/// and the company the next page starts at (`next`), null after the last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompanyPage {
    pub companies: Vec<Company>,
    pub total: i64,
    pub next: Option<String>,
}

/// A page of a company's leads, in the order they were linked: `total` across every page, and
/// the lead the next page starts at (`next`), null after the last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompanyLeads {
    pub leads: Vec<Lead>,
    pub total: i64,
    pub next: Option<String>,
}
