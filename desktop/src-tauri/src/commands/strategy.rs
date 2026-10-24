//! The window's commands on the org's strategy and each member's (docs/strategy.md): thin
//! wrappers over `AppState`'s actions (state/strategy.rs), which the MCP tools wrap too
//! (mcp/strategy.rs). The window saves a strategy whole, from its form.

use std::sync::Arc;

use tauri::State;
use xsocial_core::strategy::brief::{Brief, Task};
use xsocial_core::strategy::lint::Finding;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{History, Versioned};

use super::Result;
use crate::state::AppState;

/// How many versions a page of a strategy's history holds.
const VERSIONS_PAGE: u32 = 20;

#[tauri::command]
pub async fn strategy(state: State<'_, Arc<AppState>>) -> Result<Versioned<Strategy>> {
    state.strategy().await
}

/// Saves the org's strategy, whole, from the form (admins only).
#[tauri::command]
pub async fn save_strategy(
    state: State<'_, Arc<AppState>>,
    strategy: Strategy,
) -> Result<Versioned<Strategy>> {
    state.save_strategy(&strategy).await
}

/// A page of the org's strategy's history, the latest first, from the version `from` on.
#[tauri::command]
pub async fn strategy_versions(
    state: State<'_, Arc<AppState>>,
    from: Option<String>,
) -> Result<History<Strategy>> {
    state
        .strategy_versions(from.as_deref(), VERSIONS_PAGE)
        .await
}

#[tauri::command]
pub async fn own_strategy(state: State<'_, Arc<AppState>>) -> Result<Versioned<MemberStrategy>> {
    state.own_strategy().await
}

/// Saves the member's own strategy, whole, from the form.
#[tauri::command]
pub async fn save_own_strategy(
    state: State<'_, Arc<AppState>>,
    strategy: MemberStrategy,
) -> Result<Versioned<MemberStrategy>> {
    state.save_own_strategy(&strategy).await
}

/// A page of the member's own strategy's history, the latest first, from the version `from` on.
#[tauri::command]
pub async fn own_strategy_versions(
    state: State<'_, Arc<AppState>>,
    from: Option<String>,
) -> Result<History<MemberStrategy>> {
    state
        .own_strategy_versions(from.as_deref(), VERSIONS_PAGE)
        .await
}

/// Another member's strategy, by their user id, to read.
#[tauri::command]
pub async fn member_strategy(
    state: State<'_, Arc<AppState>>,
    member_id: String,
) -> Result<Versioned<MemberStrategy>> {
    state.member_strategy(&member_id).await
}

/// What writing `task` reads, for "See the brief".
#[tauri::command]
pub async fn brief(state: State<'_, Arc<AppState>>, task: Task) -> Result<Brief> {
    state.brief(task).await
}

/// What `text`, written for `task`, misses of its brief, for the composer to show as it is typed.
#[tauri::command]
pub async fn check_text(
    state: State<'_, Arc<AppState>>,
    text: String,
    task: Task,
) -> Result<Vec<Finding>> {
    state.check_text(&text, task).await
}
