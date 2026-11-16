//! A publication's boost's commands (docs/advocacy.md, §4): thin wrappers over `AppState`
//! (state.rs), each with its MCP tool (mcp/boosts.rs). The window calls them through `api.ts`,
//! for the composer's Boost property and a publication's Boost section.

use std::sync::Arc;

use tauri::State;

use super::Result;
use crate::models::boosts::{Boost, BoostChoice};
use crate::state::AppState;

/// The boost of the publication `publication`: boosted or not, the parts it leaves out, and its
/// advocates' parts on each LinkedIn post.
#[tauri::command]
pub async fn publication_boost(
    state: State<'_, Arc<AppState>>,
    publication: String,
) -> Result<Boost> {
    state.publication_boost(&publication).await
}

/// Chooses the publication `publication`'s boost, whole: boosted or not, and the parts it leaves
/// out; its boost then.
#[tauri::command]
pub async fn set_publication_boost(
    state: State<'_, Arc<AppState>>,
    publication: String,
    choice: BoostChoice,
) -> Result<Boost> {
    state.set_publication_boost(&publication, &choice).await
}

/// Takes the waiting boost part `id` off its post; its publication's boost then.
#[tauri::command]
pub async fn cancel_boost_part(state: State<'_, Arc<AppState>>, id: String) -> Result<Boost> {
    state.cancel_boost_part(&id).await
}

/// Tries the failed boost part `id` again, due now; its publication's boost then.
#[tauri::command]
pub async fn retry_boost_part(state: State<'_, Arc<AppState>>, id: String) -> Result<Boost> {
    state.retry_boost_part(&id).await
}
