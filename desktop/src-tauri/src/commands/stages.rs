//! The window's commands on each lead's stage (docs/warm.md): thin wrappers over `AppState`'s
//! actions (state/stages.rs), which the MCP tools wrap too (mcp/stages.rs). A lead's profile,
//! the Leads screen and Settings → Org → Stages call them through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::ids::LeadId;
use xsocial_core::stages::mark::Mark;
use xsocial_core::stages::rule::StageRule;

use super::Result;
use crate::remote::stages::{ConnectionReading, LeadStage, StagePreview};
use crate::search;
use crate::state::AppState;

/// A lead's stage, with why, its connections, marks and history.
#[tauri::command]
pub async fn read_lead_stage(
    state: State<'_, Arc<AppState>>,
    lead_id: LeadId,
) -> Result<LeadStage> {
    state.read_lead_stage(&lead_id).await
}

/// Records how leads stand to the user's LinkedIn account, as the user set them by hand; how
/// many were of the org's leads.
#[tauri::command]
pub async fn record_connections(
    state: State<'_, Arc<AppState>>,
    readings: Vec<ConnectionReading>,
) -> Result<usize> {
    state.record_connections(&readings).await
}

/// Marks leads messaged or converted, one or many (the Leads screen's selection).
#[tauri::command]
pub async fn set_lead_marks(
    state: State<'_, Arc<AppState>>,
    lead_ids: Vec<LeadId>,
    mark: Mark,
) -> Result<()> {
    state.set_lead_marks(&lead_ids, mark).await
}

/// Takes a mark back from leads, one or many.
#[tauri::command]
pub async fn clear_lead_marks(
    state: State<'_, Arc<AppState>>,
    lead_ids: Vec<LeadId>,
    mark: Mark,
) -> Result<()> {
    state.clear_lead_marks(&lead_ids, mark).await
}

/// The signed-in member's warm leads, those to connect with now, a page from `cursor` on.
#[tauri::command]
pub async fn list_leads_to_connect(
    state: State<'_, Arc<AppState>>,
    cursor: Option<String>,
) -> Result<search::Page> {
    state.list_leads_to_connect(cursor).await
}

/// The org's stage settings.
#[tauri::command]
pub async fn read_stage_rule(state: State<'_, Arc<AppState>>) -> Result<StageRule> {
    state.read_stage_rule().await
}

/// The org's leads counted in each stage by its saved stage settings and by `stage_rule`.
#[tauri::command]
pub async fn preview_stage_rule(
    state: State<'_, Arc<AppState>>,
    stage_rule: StageRule,
) -> Result<StagePreview> {
    state.preview_stage_rule(&stage_rule).await
}

/// Saves the org's stage settings (admins only).
#[tauri::command]
pub async fn set_stage_rule(state: State<'_, Arc<AppState>>, stage_rule: StageRule) -> Result<()> {
    state.set_stage_rule(&stage_rule).await
}
