//! The window's commands on the org's publications: thin wrappers over `AppState`'s actions
//! (state/publications.rs), which the MCP tools wrap too (mcp/publications.rs). The window calls
//! them through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::publications::{
    NewPublication, Publication, PublicationChange, PublicationPage, Span, Status,
};

use super::Result;
use crate::state::AppState;
use crate::state::publications::{Checked, ToCheck};

/// A page of the org's publications, the latest made first (the scheduled, soonest first), of
/// `status` when given, timed within `span` when given (a calendar's weeks), from the page
/// `from` names.
#[tauri::command]
pub async fn publications(
    state: State<'_, Arc<AppState>>,
    status: Option<Status>,
    span: Option<Span>,
    from: Option<String>,
) -> Result<PublicationPage> {
    state.publications(status, span, from.as_deref()).await
}

/// One publication, whole.
#[tauri::command]
pub async fn publication(state: State<'_, Arc<AppState>>, id: String) -> Result<Publication> {
    state.publication(&id).await
}

/// Drafts a publication in Publora, the library's files it names put in.
#[tauri::command]
pub async fn draft_publication(
    state: State<'_, Arc<AppState>>,
    draft: NewPublication,
) -> Result<Publication> {
    state.draft_publication(&draft).await
}

/// Changes a publication still being written: each part given replaces it.
#[tauri::command]
pub async fn update_publication(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: PublicationChange,
) -> Result<Publication> {
    state.update_publication(&id, &change).await
}

/// Deletes a publication in Publora; false when there was none.
#[tauri::command]
pub async fn delete_publication(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.delete_publication(&id).await
}

/// Puts a file of the library into a publication.
#[tauri::command]
pub async fn add_publication_medium(
    state: State<'_, Arc<AppState>>,
    id: String,
    asset_id: String,
) -> Result<Publication> {
    state.add_publication_medium(&id, &asset_id).await
}

/// Takes a file off a publication.
#[tauri::command]
pub async fn remove_publication_medium(
    state: State<'_, Arc<AppState>>,
    id: String,
    media_id: String,
) -> Result<Publication> {
    state.remove_publication_medium(&id, &media_id).await
}

/// Schedules a publication at `at` (milliseconds since 1970), or reschedules it.
#[tauri::command]
pub async fn schedule_publication(
    state: State<'_, Arc<AppState>>,
    id: String,
    at: i64,
) -> Result<Publication> {
    state.schedule_publication(&id, at).await
}

/// Sends a publication now.
#[tauri::command]
pub async fn publish_now(state: State<'_, Arc<AppState>>, id: String) -> Result<Publication> {
    state.publish_now(&id).await
}

/// Takes a scheduled publication back to a draft.
#[tauri::command]
pub async fn unschedule_publication(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Publication> {
    state.unschedule_publication(&id).await
}

/// The platforms' limits a publication, or one being written, breaks; none when it fits them.
#[tauri::command]
pub async fn check_publication(state: State<'_, Arc<AppState>>, asked: ToCheck) -> Result<Checked> {
    state.check_publication(asked).await
}
