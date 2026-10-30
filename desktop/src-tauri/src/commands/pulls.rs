//! The window's commands on the pull requests carrying out the org's issues: thin wrappers over
//! `AppState`'s actions (state/pulls.rs), which the MCP tools wrap too (mcp/pulls.rs). The window
//! calls them through `api.ts`: the picker's search, and an issue's Pull requests card.

use std::sync::Arc;

use tauri::State;
use xsocial_core::pulls::{Linked, Links, Pulls};

use super::Result;
use crate::remote::pulls::{PullFilter, PullNamed};
use crate::state::AppState;

/// How many PRs a page of the picker holds.
const PULLS_PAGE: u32 = 20;

/// A page of the PRs `filter` keeps, latest updated first, from GitHub's `cursor` on: the picker.
#[tauri::command]
pub async fn search_pulls(
    state: State<'_, Arc<AppState>>,
    filter: PullFilter,
    cursor: Option<String>,
) -> Result<Pulls> {
    state
        .search_pulls(&filter, cursor.as_deref(), PULLS_PAGE)
        .await
}

/// An issue's PRs, by its id or its number, for its Pull requests card.
#[tauri::command]
pub async fn issue_pulls(state: State<'_, Arc<AppState>>, key: String) -> Result<Links> {
    state.issue_pulls(&key).await
}

#[tauri::command]
pub async fn link_pull(
    state: State<'_, Arc<AppState>>,
    key: String,
    pull: PullNamed,
) -> Result<Linked> {
    state.link_pull(&key, &pull).await
}

#[tauri::command]
pub async fn unlink_pull(
    state: State<'_, Arc<AppState>>,
    key: String,
    repository_id: String,
    number: u32,
) -> Result<bool> {
    state.unlink_pull(&key, &repository_id, number).await
}
