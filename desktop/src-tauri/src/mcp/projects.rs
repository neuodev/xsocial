//! The MCP tools on the org's projects (docs/issues.md, §5.3): one tool per `AppState` action
//! (state/projects.rs), as the window's commands are (commands/projects.rs). A table of tools of
//! its own, `projects_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::edits::{Edit, Edited};
use xsocial_core::issues::project::{Project, ProjectPage, ProjectStatus};

use super::{Removed, Server, message};
use crate::remote::projects::{NewProject, ProjectChange};

/// How many projects a page holds when Claude asks for none.
const PROJECTS_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectsArgs {
    /// Only those of one of these statuses; all when empty or left out.
    #[serde(default)]
    pub statuses: Vec<ProjectStatus>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many projects, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectArgs {
    /// The project's id, from list_projects.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditProjectArgs {
    /// The project's id (from list_projects).
    pub id: String,
    /// The changes to its description, made in turn.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateProjectArgs {
    /// The project's id, from list_projects.
    pub id: String,
    /// What changes; each part left out stays.
    pub change: ProjectChange,
}

#[tool_router(router = projects_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's projects, larger outcomes some of its issues belong to, by status (backlog, planned, in-progress, then the closed: completed, canceled), then name: each with its summary, brief (markdown), priority, lead (a user id from list_org_members), start and target days, and how far its issues are (`issues`: done of all but the canceled). Keep to `statuses`. Its issues are list_issues with `project` set to its id. Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_projects(
        &self,
        Parameters(args): Parameters<ProjectsArgs>,
    ) -> Result<Json<ProjectPage>, String> {
        let limit = args.limit.unwrap_or(PROJECTS_PAGE);
        let page = self
            .state
            .projects(&args.statuses, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(description = "One of the org's projects, by its id.")]
    async fn get_project(
        &self,
        Parameters(args): Parameters<ProjectArgs>,
    ) -> Result<Json<Project>, String> {
        let project = self.state.project(&args.id).await.map_err(message)?;
        Ok(Json(project))
    }

    #[tool(
        description = "Adds a project, a larger outcome issues can belong to, made by the user: a one-line `name` (unique in the org), a one-line `summary`, a `description` (its brief, markdown), a `status` (planned when left out), a `priority`, a `leadId` (a user id from list_org_members), and `startOn` / `targetOn` days (\"2026-11-02\"; the end never before the start). Put issues in it with add_issue or update_issue's `projectId`. Returns the project."
    )]
    async fn add_project(
        &self,
        Parameters(project): Parameters<NewProject>,
    ) -> Result<Json<Project>, String> {
        let added = self.state.add_project(&project).await.map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Changes a project: its `name`, `summary`, `status`, `priority`, `leadId`, `startOn` or `targetOn`, each given in place of what it had, each left out kept; null takes off a summary, a lead or a day. Its description is changed with edit_project, never here. Returns the project."
    )]
    async fn update_project(
        &self,
        Parameters(args): Parameters<UpdateProjectArgs>,
    ) -> Result<Json<Project>, String> {
        if args.change.description.is_some() {
            return Err(
                "A project's description is changed with edit_project: give only the pieces that change."
                    .to_string(),
            );
        }
        let changed = self
            .state
            .update_project(&args.id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Edits a project's description (its brief, in markdown), as a file is edited: each of `edits` names a piece of it exactly as it stands now (`old`, read with get_project; with enough around it to stand only once, or `all` for every place) and what goes in its place (`new`; empty to take it out), made in turn. Give only what changes, never the description again. To write one where there is none, a single edit with an empty `old`. A piece not there, or there more than once, is refused and nothing changes. Returns the changes made."
    )]
    async fn edit_project(
        &self,
        Parameters(args): Parameters<EditProjectArgs>,
    ) -> Result<Json<Edited>, String> {
        let made = self
            .state
            .edit_project(&args.id, &args.edits)
            .await
            .map_err(message)?;
        Ok(Json(made))
    }

    #[tool(
        description = "Removes a project; its issues stay, belonging to none. To give up on it, set its status to canceled instead. Only when the user asks to delete it."
    )]
    async fn remove_project(
        &self,
        Parameters(args): Parameters<ProjectArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_project(&args.id).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}
