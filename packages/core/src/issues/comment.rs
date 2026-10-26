//! A comment on an issue as the API answers it (api/src/issues/comments.rs) and the desktop reads
//! it: a member's message on the issue, in markdown, in its thread, oldest first.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A comment. In JSON:
///
/// ```json
/// { "id": "…", "issueId": "…", "body": "Looks good — one thing:\n\n- the date",
///   "createdBy": "<user>", "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueComment {
    pub id: String,
    pub issue_id: String,
    /// Markdown, 1 to 10,000 characters.
    pub body: String,
    /// The member who wrote it, the only one who edits it.
    pub created_by: String,
    pub created_at: i64,
    /// Past `created_at` once it was edited.
    pub updated_at: i64,
}

/// A page of an issue's thread, oldest first, and the id of the next page's first; `None` after
/// the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueCommentPage {
    pub comments: Vec<IssueComment>,
    pub next: Option<String>,
}
