//! The window's commands of live editing: thin wrappers over `AppState`'s actions
//! (state/live.rs). Window-only, never MCP tools (state/live.rs says why). The window calls
//! them through `api.ts`; what the org's object answers comes back as events (src/live.rs).

use std::sync::Arc;

use tauri::State;
use xsocial_core::live::{Presence, Said};

use super::Result;
use crate::state::AppState;

/// Sends what the window's editor said to the org's object: an item opened or closed, a Yjs
/// update, its cursor.
#[tauri::command]
pub fn say(state: State<'_, Arc<AppState>>, said: Said) -> Result<()> {
    state.say(&said)
}

/// Who has what open in the org now.
#[tauri::command]
pub fn presences(state: State<'_, Arc<AppState>>) -> Vec<Presence> {
    state.presences()
}
