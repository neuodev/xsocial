//! The window's commands on a pull request's annotations: thin wrappers over `AppState`'s actions
//! (state/annotations.rs), which the MCP tools wrap too (mcp/annotations.rs). The PR's page calls
//! them through `api.ts`: its lines highlighted, commented, resolved and replied to.

use std::sync::Arc;

use tauri::State;
use xsocial_core::annotations::{Annotation, Annotations, Reply};

use super::Result;
use crate::remote::annotations::NewAnnotation;
use crate::state::AppState;

/// A PR's annotations, oldest first, each with its replies: placed among its page's lines.
#[tauri::command]
pub async fn annotations(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    number: u32,
) -> Result<Annotations> {
    state.annotations(&repository_id, number).await
}

/// Lines the member selected, highlighted, with a comment or without.
#[tauri::command]
pub async fn annotate(
    state: State<'_, Arc<AppState>>,
    repository_id: String,
    number: u32,
    annotation: NewAnnotation,
) -> Result<Annotation> {
    state.annotate(&repository_id, number, &annotation).await
}

#[tauri::command]
pub async fn edit_annotation(
    state: State<'_, Arc<AppState>>,
    id: String,
    body: Option<String>,
) -> Result<Annotation> {
    state.edit_annotation(&id, body.as_deref()).await
}

#[tauri::command]
pub async fn resolve_annotation(
    state: State<'_, Arc<AppState>>,
    id: String,
    resolved: bool,
) -> Result<Annotation> {
    state.resolve_annotation(&id, resolved).await
}

#[tauri::command]
pub async fn remove_annotation(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_annotation(&id).await
}

#[tauri::command]
pub async fn reply_to_annotation(
    state: State<'_, Arc<AppState>>,
    id: String,
    body: String,
) -> Result<Reply> {
    state.reply_to_annotation(&id, &body).await
}

#[tauri::command]
pub async fn edit_annotation_reply(
    state: State<'_, Arc<AppState>>,
    id: String,
    body: String,
) -> Result<Reply> {
    state.edit_annotation_reply(&id, &body).await
}

#[tauri::command]
pub async fn remove_annotation_reply(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_annotation_reply(&id).await
}
