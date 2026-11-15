//! The org's advocates' commands (docs/advocacy.md, §3): thin wrappers over `AppState`
//! (state.rs), each with its MCP tool (mcp/advocates.rs). The window calls them through
//! `api.ts`, for Org → Advocates.

use std::sync::Arc;

use tauri::State;

use super::Result;
use crate::models::advocates::{Advocate, AdvocateChange};
use crate::state::AppState;

/// The org's advocates, by their account's name.
#[tauri::command]
pub async fn advocates(state: State<'_, Arc<AppState>>) -> Result<Vec<Advocate>> {
    state.advocates().await
}

/// Makes each of the org's LinkedIn accounts `account_ids` an advocate, every part on; their
/// advocates.
#[tauri::command]
pub async fn add_advocates(
    state: State<'_, Arc<AppState>>,
    account_ids: Vec<String>,
) -> Result<Vec<Advocate>> {
    state.add_advocates(&account_ids).await
}

/// Changes the advocate `id` as `change` says; the advocate as it is then.
#[tauri::command]
pub async fn update_advocate(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: AdvocateChange,
) -> Result<Advocate> {
    state.update_advocate(&id, &change).await
}

/// Removes the advocate `id`; false when the org had none such.
#[tauri::command]
pub async fn remove_advocate(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_advocate(&id).await
}
