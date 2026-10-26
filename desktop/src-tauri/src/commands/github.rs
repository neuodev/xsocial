//! The window's commands on the org's GitHub repositories and token: thin wrappers over
//! `AppState`'s actions (state/github.rs), which the MCP tools wrap too (mcp/github.rs). The
//! window calls them through `api.ts`; asking GitHub is the agent's alone (`query_github`).

use std::sync::Arc;

use tauri::State;
use xsocial_core::github::Repository;

use super::Result;
use crate::state::AppState;
use crate::state::github::Describing;

/// The org's repositories, by owner and name.
#[tauri::command]
pub async fn repositories(state: State<'_, Arc<AppState>>) -> Result<Vec<Repository>> {
    state.repositories().await
}

/// Lists a repository by its name or address, with what it is and what to know reading it.
#[tauri::command]
pub async fn add_repository(
    state: State<'_, Arc<AppState>>,
    repository: String,
    description: String,
    context: Option<String>,
) -> Result<Repository> {
    let describing = Describing {
        description: &description,
        context: context.as_deref(),
    };
    state.add_repository(&repository, describing).await
}

/// Says anew what the repository "acme/app" is.
#[tauri::command]
pub async fn update_repository(
    state: State<'_, Arc<AppState>>,
    repository: String,
    description: String,
    context: Option<String>,
) -> Result<Repository> {
    let describing = Describing {
        description: &description,
        context: context.as_deref(),
    };
    state.update_repository(&repository, describing).await
}

/// Takes the repository "acme/app" off the list.
#[tauri::command]
pub async fn remove_repository(state: State<'_, Arc<AppState>>, repository: String) -> Result<()> {
    state.remove_repository(&repository).await
}

/// Saves the org's GitHub token; an empty one clears it.
#[tauri::command]
pub async fn set_github_token(state: State<'_, Arc<AppState>>, token: String) -> Result<()> {
    state.set_github_token(&token).await
}
