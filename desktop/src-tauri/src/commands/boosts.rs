//! A publication's boost's commands (docs/advocacy.md, §4): thin wrappers over `AppState`
//! (state.rs), each with its MCP tool (mcp/boosts.rs). The window calls them through `api.ts`,
//! for a publication's Boost section.

use std::sync::Arc;

use tauri::State;

use super::Result;
use crate::models::boosts::BoostPart;
use crate::state::AppState;

/// The boost of the publication `publication`: its advocates' parts on each LinkedIn post.
#[tauri::command]
pub async fn publication_boost(
    state: State<'_, Arc<AppState>>,
    publication: String,
) -> Result<Vec<BoostPart>> {
    state.publication_boost(&publication).await
}

/// Takes the waiting boost part `id` off its post; its publication's boost then.
#[tauri::command]
pub async fn cancel_boost_part(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<BoostPart>> {
    state.cancel_boost_part(&id).await
}

/// Tries the failed boost part `id` again, due now; its publication's boost then.
#[tauri::command]
pub async fn retry_boost_part(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<BoostPart>> {
    state.retry_boost_part(&id).await
}
