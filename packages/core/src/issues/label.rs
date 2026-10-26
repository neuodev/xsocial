//! The org's issue labels (docs/issues.md, §1): its names for kinds of issues ("Bug", "Design"),
//! apart from the leads' tags and the content tags.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One of the org's issue labels. In JSON:
/// `{ "id": "…", "name": "Bug", "createdAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueLabel {
    pub id: String,
    /// Unique in its org whatever its case, 1 to 40 characters.
    pub name: String,
    pub created_at: i64,
}
