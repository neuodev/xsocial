//! Ideas (docs/content.md, §4.1): what an org means to write about, on a board of groups it
//! names and orders, with its content tags. The shapes the API answers (api/src/content/) and
//! the desktop reads, the same on both sides.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::issues::issue::LinkedIssue;

/// One of the org's content tags, apart from the activity tags. In JSON:
/// `{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContentTag {
    pub id: String,
    /// Unique in its org whatever its case, 1 to 40 characters.
    pub name: String,
    pub created_at: i64,
}

/// A group of the Ideas board, with how many ideas it holds. In JSON:
/// `{ "id": "…", "name": "Drafting", "position": 1, "ideas": 4, "createdAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IdeaGroup {
    pub id: String,
    /// Unique in its org whatever its case, 1 to 40 characters.
    pub name: String,
    /// Its place on the board, left to right.
    pub position: i64,
    /// How many ideas it holds.
    pub ideas: i64,
    pub created_at: i64,
}

/// An idea, with its tags (by name), the refs that go with it (by id) and the issues that carry it
/// out (docs/issues.md, §5.2). In JSON:
///
/// ```json
/// { "id": "…", "groupId": "…", "position": 0, "body": "Why we hire slowly\n\n- …",
///   "createdBy": "<user>", "tags": [{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }],
///   "refIds": ["…"], "issues": [{ "id": "…", "number": 42, "title": "Draft the post",
///   "status": "in-progress", "assigneeId": "<user>" }],
///   "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    /// Its group on the board.
    pub group_id: String,
    /// Its place in its group, top to bottom; any integer, the top's the least.
    pub position: i64,
    /// Markdown, 1 to 20,000 characters.
    pub body: String,
    /// The member who wrote it.
    pub created_by: String,
    /// Its tags, by name.
    pub tags: Vec<ContentTag>,
    /// The refs that go with it.
    pub ref_ids: Vec<String>,
    /// The issues that carry it out, by number: who is on it, and how far.
    pub issues: Vec<LinkedIssue>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of ideas, in the board's order (by group left to right, then top to bottom), and the
/// id of the next page's first; `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IdeaPage {
    pub ideas: Vec<Idea>,
    pub next: Option<String>,
}

/// A comment on an idea, with the replies to it when it opens a thread, as an issue's is
/// (`issues::comment::IssueComment`; the rules both share: crate::comments). In JSON:
///
/// ```json
/// { "id": "c1", "ideaId": "i1", "parentId": null, "body": "Lead with the number.",
///   "createdBy": "<user>", "createdAt": 1792000000000, "updatedAt": 1792000000000,
///   "replies": [] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IdeaComment {
    pub id: String,
    pub idea_id: String,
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
    pub replies: Vec<IdeaComment>,
}

/// A page of an idea's threads, oldest first, each comment with its replies, and the id of the
/// next page's first; `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IdeaCommentPage {
    pub comments: Vec<IdeaComment>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_idea_as_the_api_writes_it() {
        let idea = Idea {
            id: "i".to_string(),
            group_id: "g".to_string(),
            position: -1,
            body: "Why we hire slowly".to_string(),
            created_by: "u".to_string(),
            tags: vec![ContentTag {
                id: "t".to_string(),
                name: "Hiring".to_string(),
                created_at: 1,
            }],
            ref_ids: vec!["r".to_string()],
            issues: Vec::new(),
            created_at: 1,
            updated_at: 2,
        };
        let json = serde_json::to_value(&idea).unwrap();

        assert_eq!(json["groupId"], "g");
        assert_eq!(json["refIds"], serde_json::json!(["r"]));
        assert_eq!(json["tags"][0]["createdAt"], 1);
        assert_eq!(serde_json::from_value::<Idea>(json).unwrap(), idea);
    }
}
