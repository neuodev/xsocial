//! An issue as the API answers it (api/src/issues/) and the desktop reads it, the same on both
//! sides: a piece of work, with where it stands, how urgent it is, who has it, its labels, the
//! issue it is a step of and how far its own steps are.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::label::IssueLabel;
use super::priority::Priority;
use super::project::ProjectBrief;
use super::status::Status;

/// An issue named in another's answer, its parent: enough to show and open it. In JSON:
/// `{ "id": "…", "number": 12, "title": "Launch the hiring series", "status": "in-progress" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Brief {
    pub id: String,
    pub number: i64,
    pub title: String,
    pub status: Status,
}

/// An idea an issue carries out, named in its answer: its id and its title, the first line of its
/// text (headings' and lists' marks taken off, at most 120 characters). In JSON:
/// `{ "id": "…", "title": "Why we hire slowly" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IdeaLink {
    pub id: String,
    pub title: String,
}

/// An issue named in an idea's answer, which carries the idea out: enough to show who is on it
/// and how far. In JSON: `{ "id": "…", "number": 42, "title": "Draft the hiring post",
/// "status": "in-progress", "assigneeId": "<user>" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LinkedIssue {
    pub id: String,
    pub number: i64,
    pub title: String,
    pub status: Status,
    pub assignee_id: Option<String>,
}

/// How far an issue's sub-issues are: how many are done, of all but the canceled, which no
/// longer count. `{ "done": 1, "total": 3 }` shows as "1/3"; `{ 0, 0 }` for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    pub done: i64,
    pub total: i64,
}

/// An issue, with its labels (by name). In JSON:
///
/// ```json
/// { "id": "…", "number": 42, "title": "Draft the hiring post", "description": "- why\n- how",
///   "status": "in-progress", "priority": "high", "assigneeId": "<user>", "dueOn": "2026-11-02",
///   "labels": [{ "id": "…", "name": "Writing", "createdAt": 1792000000000 }],
///   "parent": { "id": "…", "number": 12, "title": "Launch the hiring series",
///               "status": "in-progress" },
///   "project": { "id": "…", "name": "Hiring series", "status": "in-progress" },
///   "ideas": [{ "id": "…", "title": "Why we hire slowly" }],
///   "subIssues": { "done": 1, "total": 3 },
///   "createdBy": "<user>", "startedAt": 1792000000000, "completedAt": null,
///   "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub id: String,
    /// Its number in the org, from 1, shown as `#42`; never another issue's, even once removed.
    pub number: i64,
    /// One line, 1 to 255 characters.
    pub title: String,
    /// Markdown, 1 to 20,000 characters; none when it has none.
    pub description: Option<String>,
    pub status: Status,
    pub priority: Priority,
    /// The member who has it; none while no one does.
    pub assignee_id: Option<String>,
    /// When it is due, as a day: "2026-11-02".
    pub due_on: Option<String>,
    /// Its labels, by name.
    pub labels: Vec<IssueLabel>,
    /// The issue it is a step of; none for a top-level one.
    pub parent: Option<Brief>,
    /// The project it belongs to; none when it belongs to none.
    pub project: Option<ProjectBrief>,
    /// The ideas it carries out, oldest linked first.
    pub ideas: Vec<IdeaLink>,
    /// How far its own sub-issues are.
    pub sub_issues: Progress,
    /// The member who made it.
    pub created_by: String,
    /// When it was first in progress or in review (status.rs, `stamped`).
    pub started_at: Option<i64>,
    /// When it closed; none while it is open.
    pub completed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of issues, in the lists' order (by status, then priority, then newest first), and the
/// id of the next page's first; `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssuePage {
    pub issues: Vec<Issue>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_issue_as_the_api_writes_it() {
        let issue = Issue {
            id: "i".to_string(),
            number: 42,
            title: "Draft the hiring post".to_string(),
            description: None,
            status: Status::InProgress,
            priority: Priority::High,
            assignee_id: Some("u".to_string()),
            due_on: Some("2026-11-02".to_string()),
            labels: vec![IssueLabel {
                id: "l".to_string(),
                name: "Writing".to_string(),
                created_at: 1,
            }],
            parent: Some(Brief {
                id: "p".to_string(),
                number: 12,
                title: "Launch the hiring series".to_string(),
                status: Status::Todo,
            }),
            project: Some(ProjectBrief {
                id: "h".to_string(),
                name: "Hiring series".to_string(),
                status: super::super::project::ProjectStatus::InProgress,
            }),
            ideas: vec![IdeaLink {
                id: "d".to_string(),
                title: "Why we hire slowly".to_string(),
            }],
            sub_issues: Progress { done: 1, total: 3 },
            created_by: "u".to_string(),
            started_at: Some(2),
            completed_at: None,
            created_at: 1,
            updated_at: 2,
        };
        let json = serde_json::to_value(&issue).unwrap();

        assert_eq!(json["status"], "in-progress");
        assert_eq!(json["assigneeId"], "u");
        assert_eq!(json["dueOn"], "2026-11-02");
        assert_eq!(json["completedAt"], serde_json::Value::Null);
        assert_eq!(json["parent"]["number"], 12);
        assert_eq!(
            json["subIssues"],
            serde_json::json!({ "done": 1, "total": 3 })
        );
        assert_eq!(serde_json::from_value::<Issue>(json).unwrap(), issue);
    }
}
