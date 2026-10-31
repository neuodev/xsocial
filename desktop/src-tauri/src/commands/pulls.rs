//! The window's commands on the pull requests carrying out the org's issues, and their diffs:
//! thin wrappers over `AppState`'s actions (state/pulls.rs, state/diffs.rs), which the MCP tools
//! wrap too (mcp/pulls.rs). The window calls them through `api.ts`: the picker's search, an
//! issue's PRs, and a PR's page.

use std::sync::Arc;

use tauri::State;
use xsocial_core::diffs::{Content, Diff, Diffs, PullFiles, Snapshot, Viewed};
use xsocial_core::pulls::{Linked, Links, Pulls};

use super::Result;
use crate::differ::progress::Progress;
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

/// Starts a diff of a PR (its repository's id and its number), superseding the one under way:
/// the PR's page, after the member confirms starting over.
#[tauri::command]
pub async fn start_diff(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    number: u32,
) -> Result<Diff> {
    state.start_diff(&repository_id, number).await
}

/// A PR's latest diffs, newest first: the PR's page shows the first, and whether it is outdated.
#[tauri::command]
pub async fn pull_diffs(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    number: u32,
) -> Result<Diffs> {
    state.pull_diffs(&repository_id, number).await
}

#[tauri::command]
pub async fn diff(state: State<'_, Arc<AppState>>, id: String) -> Result<Diff> {
    state.diff(&id).await
}

/// A diff's files, each with its patch, as the PR's page shows them in its groups' order.
#[tauri::command]
pub async fn diff_files(state: State<'_, Arc<AppState>>, id: String) -> Result<Snapshot> {
    state.diff_files(&id).await
}

/// The diff's files the member marked viewed: the PR's page checks them in its tree.
#[tauri::command]
pub async fn diff_views(state: State<'_, Arc<AppState>>, id: String) -> Result<Viewed> {
    state.diff_views(&id).await
}

/// Marks the diff's files at `paths` viewed, or unmarks them: a file's box, or a folder's.
#[tauri::command]
pub async fn mark_diff_views(
    state: State<'_, Arc<AppState>>,
    id: String,
    paths: Vec<String>,
    viewed: bool,
) -> Result<Viewed> {
    state.mark_diff_views(&id, &paths, viewed).await
}

/// A repository's file at a commit: the PR's page draws an SVG at its base and its head.
#[tauri::command]
pub async fn repository_content(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    path: String,
    commit: String,
) -> Result<Content> {
    state
        .repository_content(&repository_id, &path, &commit)
        .await
}

/// How far the diff this desktop builds is, for a PR's page opened mid-build; null while none.
#[tauri::command]
pub fn diff_progress(state: State<'_, Arc<AppState>>) -> Option<Progress> {
    state.diff_progress()
}

/// A PR's files as GitHub lists them now: its page before it is prepared for review.
#[tauri::command]
pub async fn pull_files(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    number: u32,
) -> Result<PullFiles> {
    state.pull_files(&repository_id, number).await
}
