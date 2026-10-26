//! Projects (docs/issues.md, §1): a larger outcome some of the org's issues belong to, with a lead,
//! a status and dates, Linear's. An issue need not belong to one. The shapes the API answers
//! (api/src/issues/projects.rs) and the desktop reads.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::issue::Progress;
use super::priority::Priority;
use crate::text_enum;

/// Where a project stands, in the lists' order: not planned yet, planned, under way, then the
/// closed (completed, canceled).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectStatus {
    Backlog,
    Planned,
    InProgress,
    Completed,
    Canceled,
}

text_enum!(ProjectStatus {
    Backlog => "backlog",
    Planned => "planned",
    InProgress => "in-progress",
    Completed => "completed",
    Canceled => "canceled",
});

/// Every project status, in the lists' order (a status's place here is its rank).
pub const PROJECT_STATUSES: [ProjectStatus; 5] = [
    ProjectStatus::Backlog,
    ProjectStatus::Planned,
    ProjectStatus::InProgress,
    ProjectStatus::Completed,
    ProjectStatus::Canceled,
];

impl ProjectStatus {
    /// The status of `text`; none for a text no status has.
    ///
    ///   "in-progress" → InProgress; "active" → none
    pub fn of(text: &str) -> Option<ProjectStatus> {
        PROJECT_STATUSES
            .into_iter()
            .find(|status| status.as_str() == text)
    }
}

/// A project. In JSON:
///
/// ```json
/// { "id": "…", "name": "Hiring series", "summary": "Five posts on how we hire",
///   "description": "## Why\n…", "status": "in-progress", "priority": "high",
///   "leadId": "<user>", "startOn": "2026-11-02", "targetOn": "2026-12-18",
///   "issues": { "done": 3, "total": 8 }, "createdBy": "<user>",
///   "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    /// 1 to 80 characters, unique in its org whatever its case.
    pub name: String,
    /// One line on what it is for, up to 255 characters; none when it has none.
    pub summary: Option<String>,
    /// Its brief, in markdown, up to 20,000 characters; none when it has none.
    pub description: Option<String>,
    pub status: ProjectStatus,
    pub priority: Priority,
    /// The member who leads it; none while no one does.
    pub lead_id: Option<String>,
    /// When it starts and is meant to end, as days ("2026-11-02"); the start never after the end.
    pub start_on: Option<String>,
    pub target_on: Option<String>,
    /// How far its issues are: done of all but the canceled, as a parent's sub-issues are.
    pub issues: Progress,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of projects, in the lists' order (by status, then name), and the id of the next page's
/// first; `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectPage {
    pub projects: Vec<Project>,
    pub next: Option<String>,
}

/// A project named in an issue's answer: enough to show and open it. In JSON:
/// `{ "id": "…", "name": "Hiring series", "status": "in-progress" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectBrief {
    pub id: String,
    pub name: String,
    pub status: ProjectStatus,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_status_back_from_its_text() {
        for status in PROJECT_STATUSES {
            assert_eq!(ProjectStatus::of(status.as_str()), Some(status));
        }
        assert_eq!(ProjectStatus::of("active"), None);
    }

    #[test]
    fn reads_a_project_as_the_api_writes_it() {
        let project = Project {
            id: "p".to_string(),
            name: "Hiring series".to_string(),
            summary: None,
            description: None,
            status: ProjectStatus::InProgress,
            priority: Priority::High,
            lead_id: Some("u".to_string()),
            start_on: Some("2026-11-02".to_string()),
            target_on: None,
            issues: Progress { done: 3, total: 8 },
            created_by: "u".to_string(),
            created_at: 1,
            updated_at: 2,
        };
        let json = serde_json::to_value(&project).unwrap();

        assert_eq!(json["status"], "in-progress");
        assert_eq!(json["leadId"], "u");
        assert_eq!(json["issues"]["total"], 8);
        assert_eq!(serde_json::from_value::<Project>(json).unwrap(), project);
    }
}
