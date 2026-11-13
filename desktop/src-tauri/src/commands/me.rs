//! The window's commands on the signed-in user's own details, their name and picture: thin
//! wrappers over `AppState`'s actions (state/me.rs), which the MCP tools wrap too (mcp.rs). The
//! window calls them through `api.ts`, and shows a member's picture through `xsocial://`
//! (src/protocol.rs).
//!
//! A picture is picked in the system's picker, opened from here, so its path never passes through
//! the window.

use std::sync::Arc;

use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use super::Result;
use crate::cloud::{AccountChange, User};
use crate::state::{AppState, Error};

/// Changes what `change` gives of the user's details (`{ "name": "Jane Doe" }`), each left out
/// kept, and the account as it is now.
#[tauri::command]
pub async fn update_account(
    state: State<'_, Arc<AppState>>,
    change: AccountChange,
) -> Result<User> {
    state.update_account(&change).await
}

/// Opens the system's picker for an image, and makes the one chosen the user's picture: the
/// account as it is now, or `None` when the user cancelled.
#[tauri::command]
pub async fn pick_picture(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<Option<User>> {
    // The picker, kept to the images a picture can be made of, answering on a one-shot channel
    // when the user chooses or cancels.
    let (chosen, picked) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose your picture")
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .pick_file(move |file| {
            let _ = chosen.send(file);
        });

    // A dropped sender (the picker closed some other way) counts as cancelled.
    let Some(file) = picked.await.ok().flatten() else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|error| Error(format!("could not use that file: {error}")))?;
    state.set_picture_file(&path).await.map(Some)
}

/// Takes the user's picture off, so their initials show, and the account as it is now.
#[tauri::command]
pub async fn remove_picture(state: State<'_, Arc<AppState>>) -> Result<User> {
    state.remove_picture().await
}
