//! The window's commands on the org's refs: thin wrappers over `AppState`'s actions
//! (state/refs.rs), which the MCP tools wrap too (mcp/refs.rs). The window calls them through
//! `api.ts`.

use std::sync::Arc;

use tauri::State;

use super::Result;
use crate::models::refs::{Ref, RefPage};
use crate::remote::refs::RefFilter;
use crate::state::AppState;
use crate::state::refs::{PagePart, RefsToAdd};

/// How many refs a page of the Refs section holds.
const REFS_PAGE: u32 = 50;

/// A page of the refs `filter` keeps, the latest saved first, from the ref `from` on.
#[tauri::command]
pub async fn refs(
    state: State<'_, Arc<AppState>>,
    filter: RefFilter,
    from: Option<String>,
) -> Result<RefPage> {
    state.refs(&filter, from.as_deref(), REFS_PAGE).await
}

/// Saves activities, web addresses (read natively) and texts as refs, with their tags.
#[tauri::command]
pub async fn add_refs(state: State<'_, Arc<AppState>>, refs: RefsToAdd) -> Result<Vec<Ref>> {
    state.add_refs(refs).await
}

/// The part of a link's page from character `from` on, to read it in the window.
#[tauri::command]
pub async fn read_ref(
    state: State<'_, Arc<AppState>>,
    id: String,
    from: usize,
) -> Result<PagePart> {
    state.read_ref(&id, from).await
}

/// Writes the note on a ref; a blank one, or none, takes it off.
#[tauri::command]
pub async fn set_ref_note(
    state: State<'_, Arc<AppState>>,
    id: String,
    note: Option<String>,
) -> Result<Ref> {
    state.set_ref_note(&id, note).await
}

/// Gives a ref these content tags, in place of those it had.
#[tauri::command]
pub async fn tag_ref(
    state: State<'_, Arc<AppState>>,
    id: String,
    tag_ids: Vec<String>,
) -> Result<Ref> {
    state.tag_ref(&id, &tag_ids).await
}

#[tauri::command]
pub async fn remove_ref(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_ref(&id).await
}
