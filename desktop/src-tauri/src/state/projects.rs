//! The actions on the org's projects (docs/issues.md): each lives once, here, on `AppState`; the
//! window's commands (commands/projects.rs) and the MCP tools (mcp/projects.rs) are thin wrappers
//! over them, as the issues' are (state/issues.rs).
//!
//! Each change tells the window at once (`notify`): the projects, and the issues, which name
//! their project.

use xsocial_core::issues::project::{Project, ProjectPage, ProjectStatus};

use super::issues::MAX_ISSUES_PAGE;
use xsocial_core::edits::{Edit, Edited, edited};

use super::{AppState, Error, Topic, written};
use crate::remote::projects::{NewProject, ProjectChange};

impl AppState {
    /// Up to `limit` (at most 100) of the org's projects of one of `statuses` (any when empty),
    /// by status then name, from the project `from` on (the previous page's `next`).
    pub async fn projects(
        &self,
        statuses: &[ProjectStatus],
        from: Option<&str>,
        limit: u32,
    ) -> Result<ProjectPage, Error> {
        let limit = limit.clamp(1, MAX_ISSUES_PAGE);
        self.account.remote()?.projects(statuses, from, limit).await
    }

    /// The org's project `id`.
    pub async fn project(&self, id: &str) -> Result<Project, Error> {
        self.account
            .remote()?
            .project(id)
            .await?
            .ok_or_else(no_such_project)
    }

    /// Adds `project`, made by the member (planned when no status is given).
    pub async fn add_project(&self, project: &NewProject) -> Result<Project, Error> {
        let added = self.account.remote()?.add_project(project).await?;
        (self.notify)(&[Topic::Projects]);
        Ok(added)
    }

    /// Makes `edits` to the project `id`'s description as it stands now (read first; none is an
    /// empty one), and saves it, as `edit_issue` does an issue's (state/issues.rs).
    pub async fn edit_project(&self, id: &str, edits: &[Edit]) -> Result<Edited, Error> {
        let project = self.project(id).await?;
        let before = project.description.unwrap_or_default();
        let (after, made) = edited(&before, edits).map_err(Error)?;
        let change = ProjectChange {
            description: Some(written(after)),
            ..ProjectChange::default()
        };
        self.update_project(id, &change).await?;
        Ok(made)
    }

    /// Changes what `change` gives of the project `id`, each part in place of what it had.
    pub async fn update_project(&self, id: &str, change: &ProjectChange) -> Result<Project, Error> {
        let changed = self
            .account
            .remote()?
            .update_project(id, change)
            .await?
            .ok_or_else(no_such_project)?;
        (self.notify)(&[Topic::Projects, Topic::Issues]);
        Ok(changed)
    }

    /// Removes the project `id`, its issues staying with none; whether there was one.
    pub async fn remove_project(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_project(id).await?;
        if removed {
            (self.notify)(&[Topic::Projects, Topic::Issues]);
        }
        Ok(removed)
    }
}

fn no_such_project() -> Error {
    Error("no such project".to_string())
}
