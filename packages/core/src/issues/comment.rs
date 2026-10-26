//! A comment on an issue as the API answers it (api/src/issues/comments.rs) and the desktop reads
//! it: a member's message on the issue, in markdown, in its thread, oldest first. A comment opens
//! a thread, and the replies to it follow in it, one level deep, as Linear's do: a reply is never
//! replied to itself (crate::comments, `reply_problem`, the rules every subject's comments share).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A comment, with the replies to it when it opens a thread. In JSON:
///
/// ```json
/// { "id": "c1", "issueId": "i1", "parentId": null, "body": "Looks good — one thing:\n\n- the date",
///   "createdBy": "<user>", "createdAt": 1792000000000, "updatedAt": 1792000000000,
///   "replies": [{ "id": "c2", "issueId": "i1", "parentId": "c1", "body": "Fixed.", …,
///                 "replies": [] }] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueComment {
    pub id: String,
    pub issue_id: String,
    /// The comment it replies to, which opens its thread; `None` for one that opens a thread.
    pub parent_id: Option<String>,
    /// Markdown, 1 to 10,000 characters.
    pub body: String,
    /// The member who wrote it, the only one who edits it.
    pub created_by: String,
    pub created_at: i64,
    /// Past `created_at` once it was edited.
    pub updated_at: i64,
    /// The replies to it, oldest first; always empty on a reply. Missing from a database row,
    /// which the API fills in for a page of threads.
    #[serde(default)]
    pub replies: Vec<IssueComment>,
}

/// A page of an issue's threads, oldest first, each comment with its replies, and the id of the
/// next page's first; `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueCommentPage {
    pub comments: Vec<IssueComment>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_row_without_replies_as_having_none() {
        let row = r#"{ "id": "c1", "issueId": "i1", "parentId": null, "body": "Hi",
                       "createdBy": "jane", "createdAt": 1, "updatedAt": 1 }"#;

        let read: IssueComment = serde_json::from_str(row).unwrap();

        assert_eq!(read.replies, Vec::new());
        assert_eq!(read.parent_id, None);
    }
}
