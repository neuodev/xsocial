//! The window's commands on the LinkedIn pages the member's account viewed (docs/visits.md):
//! thin wrappers over `AppState`'s actions (state/visits.rs), which the MCP tools wrap too
//! (mcp/visits.rs). Settings → LinkedIn health and the sidebar's meter call them through
//! `api.ts`. Recording visits is the extension's, through MCP, so it has no command here.

use std::sync::Arc;

use tauri::State;
use xsocial_core::visits::{LinkedinPlan, MemberVisits, VisitLimits};

use super::Result;
use crate::remote::visits::PlanLimitsList;
use crate::state::AppState;

/// The member's own visits: counts, limits, levels and the last 30 days.
#[tauri::command]
pub async fn count_visits(state: State<'_, Arc<AppState>>) -> Result<MemberVisits> {
    state.count_visits().await
}

/// Another member's visits, for an admin: counts only.
#[tauri::command]
pub async fn count_member_visits(
    state: State<'_, Arc<AppState>>,
    member_id: String,
) -> Result<MemberVisits> {
    state.count_member_visits(&member_id).await
}

/// Every LinkedIn plan's limits.
#[tauri::command]
pub async fn list_visit_limits(state: State<'_, Arc<AppState>>) -> Result<PlanLimitsList> {
    state.list_visit_limits().await
}

/// Sets one plan's three limits, for an admin.
#[tauri::command]
pub async fn set_visit_limits(
    state: State<'_, Arc<AppState>>,
    plan: LinkedinPlan,
    limits: VisitLimits,
) -> Result<PlanLimitsList> {
    state.set_visit_limits(plan, &limits).await
}

/// Sets the member's LinkedIn plan; `null` forgets it.
#[tauri::command]
pub async fn set_linkedin_plan(
    state: State<'_, Arc<AppState>>,
    plan: Option<LinkedinPlan>,
) -> Result<()> {
    state.set_linkedin_plan(plan).await
}

/// Turns counting the member's own LinkedIn browsing on or off. The window's alone: Claude has
/// no tool for it.
#[tauri::command]
pub async fn set_count_browsing(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_count_browsing(enabled).await
}
