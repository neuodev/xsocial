//! The org's projects, on the API (api/src/issues/projects.rs): larger outcomes its issues may
//! belong to, the org's, so any member makes and changes them. The answers are packages/core's
//! (`issues::project`); what the app sends is here ([`NewProject`], [`ProjectChange`]), the shapes
//! the window's commands and the MCP tools take too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::issues::priority::Priority;
use xsocial_core::issues::project::{Project, ProjectPage, ProjectStatus};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

/// A project to add. In JSON: `{ "name": "Hiring series", "summary": "Five posts on how we hire",
/// "status": "planned", "leadId": "<user>", "startOn": "2026-11-02", "targetOn": "2026-12-18" }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProject {
    /// One line, up to 80 characters, unique in the org whatever its case.
    pub name: String,
    /// One line on what it is for, up to 255 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Its brief, in markdown, up to 20,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Where it stands; planned when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
    /// How urgent it is; none when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// The member who leads it (a user id from list_org_members).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_id: Option<String>,
    /// When it starts and is meant to end, days ("2026-11-02"), the end never before the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_on: Option<String>,
}

/// What changes of a project: each part given replaces what it had, each left out stays; `null`
/// takes off a summary, a description, a lead or a day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub summary: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    // Written whole by the window only: left out of the schema MCP clients read, as an agent
    // changes a description by its edits (`edit_project`).
    #[schemars(skip)]
    pub description: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// The member who leads it from now on; null for no one.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub lead_id: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub start_on: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub target_on: Option<Option<String>>,
}

impl Remote {
    /// Up to `limit` of the org's projects of one of `statuses` (any when empty), by status then
    /// name, from the project `from` on (the previous page's `next`).
    pub async fn projects(
        &self,
        statuses: &[ProjectStatus],
        from: Option<&str>,
        limit: u32,
    ) -> Result<ProjectPage, Error> {
        let statuses: Vec<&str> = statuses.iter().map(|status| status.as_str()).collect();
        let statuses = (!statuses.is_empty()).then(|| statuses.join(","));
        self.get(&query(
            "/projects",
            &[
                ("status", statuses),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's project `id`; `None` when there is no such project.
    pub async fn project(&self, id: &str) -> Result<Option<Project>, Error> {
        self.maybe(&format!("/projects/{}", segment(id))).await
    }

    /// Adds `project`, made by the member.
    pub async fn add_project(&self, project: &NewProject) -> Result<Project, Error> {
        self.post("/projects", json!(project)).await
    }

    /// Changes what `change` gives of the project `id`; `None` when there is no such project.
    pub async fn update_project(
        &self,
        id: &str,
        change: &ProjectChange,
    ) -> Result<Option<Project>, Error> {
        self.put_or_missing(&format!("/projects/{}", segment(id)), json!(change))
            .await
    }

    /// Removes the project `id`, its issues staying with none; whether there was one.
    pub async fn remove_project(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/projects/{}", segment(id))).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::issues::{IssueFilter, NewIssue};
    use crate::remote::tests::Test;

    // A member makes a project, puts an issue in it and sees its progress; the admin renames it,
    // lists it by status and removes it, its issue staying.
    #[tokio::test]
    async fn makes_projects_and_puts_issues_in_them() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();

        let project = as_omar
            .add_project(&NewProject {
                name: "Hiring series".to_string(),
                start_on: Some("2026-11-02".to_string()),
                ..NewProject::default()
            })
            .await
            .unwrap();
        assert_eq!(project.status, ProjectStatus::Planned);
        let issue = as_omar
            .add_issue(&NewIssue {
                title: "Draft the post".to_string(),
                project_id: Some(project.id.clone()),
                ..NewIssue::default()
            })
            .await
            .unwrap();
        assert_eq!(
            issue.project.map(|brief| brief.name).as_deref(),
            Some("Hiring series")
        );
        let its = IssueFilter {
            project: Some(project.id.clone()),
            ..IssueFilter::default()
        };
        assert_eq!(
            as_jane.issues(&its, None, 50).await.unwrap().issues.len(),
            1
        );

        let renamed = as_jane
            .update_project(
                &project.id,
                &ProjectChange {
                    name: Some("Hiring".to_string()),
                    status: Some(ProjectStatus::InProgress),
                    start_on: Some(None),
                    ..ProjectChange::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(renamed.name, "Hiring");
        assert_eq!(renamed.start_on, None);
        assert_eq!(renamed.issues.total, 1);
        let under_way = as_jane
            .projects(&[ProjectStatus::InProgress], None, 50)
            .await
            .unwrap();
        assert_eq!(under_way.projects.len(), 1);

        assert!(as_jane.remove_project(&project.id).await.unwrap());
        assert!(as_jane.project(&project.id).await.unwrap().is_none());
        let kept = as_jane.issue(&issue.id).await.unwrap().unwrap();
        assert_eq!(kept.project, None);
    }
}
