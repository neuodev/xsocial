//! The window's commands on the org's lead tags and company tags, and on what each lead and
//! company is tagged with: thin wrappers over `AppState`'s actions (state/tagging.rs), which the
//! MCP tools wrap too (mcp/tagging.rs). The window calls them through `api.ts`.

use std::sync::Arc;

use tauri::State;

use super::Result;
use crate::models::companies::Company;
use crate::models::leads::Lead;
use crate::models::tagging::{Subject, SubjectTag};
use crate::state::AppState;

/// The org's tags of `subject` ("lead" or "company").
#[tauri::command]
pub async fn subject_tags(
    state: State<'_, Arc<AppState>>,
    subject: Subject,
) -> Result<Vec<SubjectTag>> {
    state.subject_tags(subject).await
}

#[tauri::command]
pub async fn add_subject_tag(
    state: State<'_, Arc<AppState>>,
    subject: Subject,
    name: String,
    description: String,
) -> Result<SubjectTag> {
    state.add_subject_tag(subject, &name, &description).await
}

#[tauri::command]
pub async fn update_subject_tag(
    state: State<'_, Arc<AppState>>,
    subject: Subject,
    id: String,
    name: String,
    description: String,
) -> Result<SubjectTag> {
    state
        .update_subject_tag(subject, &id, &name, &description)
        .await
}

#[tauri::command]
pub async fn remove_subject_tag(
    state: State<'_, Arc<AppState>>,
    subject: Subject,
    id: String,
) -> Result<bool> {
    state.remove_subject_tag(subject, &id).await
}

/// Sets a lead's tags to exactly `tag_ids`.
#[tauri::command]
pub async fn tag_lead(
    state: State<'_, Arc<AppState>>,
    id: String,
    tag_ids: Vec<String>,
) -> Result<Lead> {
    state.tag_lead(&id, &tag_ids).await
}

/// Sets a company's tags to exactly `tag_ids`.
#[tauri::command]
pub async fn tag_company(
    state: State<'_, Arc<AppState>>,
    id: String,
    tag_ids: Vec<String>,
) -> Result<Company> {
    state.tag_company(&id, &tag_ids).await
}
