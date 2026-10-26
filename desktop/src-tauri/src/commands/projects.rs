//! The window's commands on the org's projects: thin wrappers over `AppState`'s actions
//! (state/projects.rs), which the MCP tools wrap too (mcp/projects.rs). The window calls them
//! through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::issues::project::{Project, ProjectPage, ProjectStatus};

use super::Result;
use crate::remote::projects::{NewProject, ProjectChange};
use crate::state::AppState;

/// How many projects a page of the list holds.
const PROJECTS_PAGE: u32 = 50;

/// A page of the projects of `statuses` (any when empty), from the project `from` on.
#[tauri::command]
pub async fn projects(
    state: State<'_, Arc<AppState>>,
    statuses: Vec<ProjectStatus>,
    from: Option<String>,
) -> Result<ProjectPage> {
    state
        .projects(&statuses, from.as_deref(), PROJECTS_PAGE)
        .await
}

/// One project, for its page.
#[tauri::command]
pub async fn project(state: State<'_, Arc<AppState>>, id: String) -> Result<Project> {
    state.project(&id).await
}

#[tauri::command]
pub async fn add_project(state: State<'_, Arc<AppState>>, project: NewProject) -> Result<Project> {
    state.add_project(&project).await
}

#[tauri::command]
pub async fn update_project(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: ProjectChange,
) -> Result<Project> {
    state.update_project(&id, &change).await
}

#[tauri::command]
pub async fn remove_project(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_project(&id).await
}
