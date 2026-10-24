//! The window's commands on the org's ideas, the Ideas board's groups and its content tags:
//! thin wrappers over `AppState`'s actions (state/content.rs), which the MCP tools wrap too
//! (mcp/content.rs). The window calls them through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::ideas::{ContentTag, Idea, IdeaGroup, IdeaPage};

use super::Result;
use crate::remote::ideas::{IdeaChange, IdeaFilter, NewIdea};
use crate::state::AppState;

/// How many ideas a page of a board's column holds.
const IDEAS_PAGE: u32 = 50;

/// A page of the ideas `filter` keeps (a board's column: one group's), from the idea `from` on.
#[tauri::command]
pub async fn ideas(
    state: State<'_, Arc<AppState>>,
    filter: IdeaFilter,
    from: Option<String>,
) -> Result<IdeaPage> {
    state.ideas(&filter, from.as_deref(), IDEAS_PAGE).await
}

/// One idea, for its side peek.
#[tauri::command]
pub async fn idea(state: State<'_, Arc<AppState>>, id: String) -> Result<Idea> {
    state.idea(&id).await
}

#[tauri::command]
pub async fn add_idea(state: State<'_, Arc<AppState>>, idea: NewIdea) -> Result<Idea> {
    state.add_idea(&idea).await
}

#[tauri::command]
pub async fn update_idea(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: IdeaChange,
) -> Result<Idea> {
    state.update_idea(&id, &change).await
}

/// Moves an idea into a group, at `index` from its top: the board's arrows.
#[tauri::command]
pub async fn move_idea(
    state: State<'_, Arc<AppState>>,
    id: String,
    group_id: String,
    index: u32,
) -> Result<Idea> {
    state.move_idea(&id, &group_id, index).await
}

#[tauri::command]
pub async fn remove_idea(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_idea(&id).await
}

#[tauri::command]
pub async fn idea_groups(state: State<'_, Arc<AppState>>) -> Result<Vec<IdeaGroup>> {
    state.idea_groups().await
}

#[tauri::command]
pub async fn add_idea_group(state: State<'_, Arc<AppState>>, name: String) -> Result<IdeaGroup> {
    state.add_idea_group(&name).await
}

#[tauri::command]
pub async fn rename_idea_group(
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
) -> Result<IdeaGroup> {
    state.rename_idea_group(&id, &name).await
}

#[tauri::command]
pub async fn order_idea_groups(
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> Result<Vec<IdeaGroup>> {
    state.order_idea_groups(&ids).await
}

#[tauri::command]
pub async fn remove_idea_group(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_idea_group(&id).await
}

#[tauri::command]
pub async fn content_tags(state: State<'_, Arc<AppState>>) -> Result<Vec<ContentTag>> {
    state.content_tags().await
}

#[tauri::command]
pub async fn add_content_tag(state: State<'_, Arc<AppState>>, name: String) -> Result<ContentTag> {
    state.add_content_tag(&name).await
}

#[tauri::command]
pub async fn rename_content_tag(
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
) -> Result<ContentTag> {
    state.rename_content_tag(&id, &name).await
}

#[tauri::command]
pub async fn remove_content_tag(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_content_tag(&id).await
}
