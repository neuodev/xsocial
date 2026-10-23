//! The profiles the user never wants as leads. Each is kept in its canonical form
//! (models::leads::canonical_url), so "linkedin.com/in/Jane-Doe/" and
//! "https://eg.linkedin.com/in/jane-doe" are one entry, and match the lead they would become.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A profile on the blocklist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub id: String,
    /// The profile, canonical: "https://www.linkedin.com/in/jane-doe".
    pub linkedin_url: String,
    /// When it was blocked, in milliseconds.
    pub created_at: i64,
}
