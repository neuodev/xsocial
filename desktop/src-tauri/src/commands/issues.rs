//! The window's commands on the org's issues and their labels: thin wrappers over `AppState`'s
//! actions (state/issues.rs), which the MCP tools wrap too (mcp/issues.rs). The window calls
//! them through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::issues::comment::{IssueComment, IssueCommentPage};
use xsocial_core::issues::issue::{Issue, IssuePage};
use xsocial_core::issues::label::IssueLabel;

use super::Result;
use crate::remote::issues::{IssueChange, IssueFilter, NewIssue};
use crate::state::AppState;

/// How many issues a page of a list holds.
const ISSUES_PAGE: u32 = 50;

/// A page of the issues `filter` keeps (My issues, the backlog, …), from the issue `from` on.
#[tauri::command]
pub async fn issues(
    state: State<'_, Arc<AppState>>,
    filter: IssueFilter,
    from: Option<String>,
) -> Result<IssuePage> {
    state.issues(&filter, from.as_deref(), ISSUES_PAGE).await
}

/// One issue, by its id or its number, for its side peek.
#[tauri::command]
pub async fn issue(state: State<'_, Arc<AppState>>, key: String) -> Result<Issue> {
    state.issue(&key).await
}

#[tauri::command]
pub async fn add_issue(state: State<'_, Arc<AppState>>, issue: NewIssue) -> Result<Issue> {
    state.add_issue(&issue).await
}

#[tauri::command]
pub async fn update_issue(
    state: State<'_, Arc<AppState>>,
    key: String,
    change: IssueChange,
) -> Result<Issue> {
    state.update_issue(&key, &change).await
}

#[tauri::command]
pub async fn remove_issue(state: State<'_, Arc<AppState>>, key: String) -> Result<bool> {
    state.remove_issue(&key).await
}

/// A page of an issue's comments, oldest first, from the comment `from` on: its thread in the peek.
#[tauri::command]
pub async fn issue_comments(
    state: State<'_, Arc<AppState>>,
    key: String,
    from: Option<String>,
) -> Result<IssueCommentPage> {
    state
        .issue_comments(&key, from.as_deref(), ISSUES_PAGE)
        .await
}

#[tauri::command]
pub async fn comment_on_issue(
    state: State<'_, Arc<AppState>>,
    key: String,
    body: String,
    reply_to: Option<String>,
) -> Result<IssueComment> {
    state
        .comment_on_issue(&key, &body, reply_to.as_deref())
        .await
}

#[tauri::command]
pub async fn edit_issue_comment(
    state: State<'_, Arc<AppState>>,
    id: String,
    body: String,
) -> Result<IssueComment> {
    state.edit_issue_comment(&id, &body).await
}

#[tauri::command]
pub async fn remove_issue_comment(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_issue_comment(&id).await
}

#[tauri::command]
pub async fn issue_labels(state: State<'_, Arc<AppState>>) -> Result<Vec<IssueLabel>> {
    state.issue_labels().await
}

#[tauri::command]
pub async fn add_issue_label(state: State<'_, Arc<AppState>>, name: String) -> Result<IssueLabel> {
    state.add_issue_label(&name).await
}

#[tauri::command]
pub async fn rename_issue_label(
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
) -> Result<IssueLabel> {
    state.rename_issue_label(&id, &name).await
}

#[tauri::command]
pub async fn remove_issue_label(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_issue_label(&id).await
}
