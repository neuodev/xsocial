//! The window's commands on the org's skills: thin wrappers over `AppState`'s actions
//! (state/skills.rs), which the MCP tools wrap too (mcp/skills.rs). A skill is named by its
//! name, unique in the org.
//!
//! A skill picked opens the system's picker from here, so its path never passes through the
//! window; one dropped comes from the window as its bytes ([`add_skill_bytes`], read as an
//! asset dropped is: commands/assets.rs, `pasted_of`).

use std::sync::Arc;

use tauri::ipc::Request;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use xsocial_core::skills::Skill;

use super::Result;
use super::assets::pasted_of;
use crate::state::skills::Opened;
use crate::state::{AppState, Error};

/// All the org's skills, by name, on and off.
#[tauri::command]
pub async fn skills(state: State<'_, Arc<AppState>>) -> Result<Vec<Skill>> {
    state.skills().await
}

/// The org's skill `name`, opened: its SKILL.md and its files.
#[tauri::command]
pub async fn skill(state: State<'_, Arc<AppState>>, name: String) -> Result<Opened> {
    state.skill(&name).await
}

/// The text of the file at `path` in the org's skill `name`.
#[tauri::command]
pub async fn read_skill_file(
    state: State<'_, Arc<AppState>>,
    name: String,
    path: String,
) -> Result<String> {
    state.read_skill_file(&name, &path).await
}

/// Opens the system's file picker for a skill (a zip, a `.skill` or a SKILL.md) and adds it;
/// `None` when the user cancelled.
#[tauri::command]
pub async fn pick_skill(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<Option<Skill>> {
    // The picker, kept to the files a skill comes as, answering on a one-shot channel when the
    // user chooses or cancels; a dropped sender counts as cancelled.
    let (chosen, picked) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Add a skill")
        .add_filter("Skills", &["zip", "skill", "md"])
        .pick_file(move |file| {
            let _ = chosen.send(file);
        });
    let Some(file) = picked.await.ok().flatten() else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|error| Error(format!("could not use that file: {error}")))?;
    state.add_skill_file(&path).await.map(Some)
}

/// Adds the skill in a file the window dropped: its bytes as the call's raw body, its name
/// (URI-encoded) as the `x-name` header, as an asset dropped is sent:
///
/// ```text
/// invoke("add_skill_bytes", bytes, { headers: { "x-name": "pptx.skill", "x-mime": "" } })
/// ```
#[tauri::command]
pub async fn add_skill_bytes(
    state: State<'_, Arc<AppState>>,
    request: Request<'_>,
) -> Result<Skill> {
    let dropped = pasted_of(&request)?;
    state.add_skill_bytes(&dropped.name, dropped.bytes).await
}

/// Fetches the skill in a public GitHub repository's folder at `address` and adds it, or saves
/// it again as a new version.
#[tauri::command]
pub async fn import_skill(state: State<'_, Arc<AppState>>, address: String) -> Result<Skill> {
    state.import_skill(&address).await
}

/// Adds a skill written in the app: its SKILL.md as `text`.
#[tauri::command]
pub async fn write_skill(state: State<'_, Arc<AppState>>, text: String) -> Result<Skill> {
    state.write_skill(&text).await
}

/// Rewrites the SKILL.md of the org's skill `name` as `text`, its other files kept.
#[tauri::command]
pub async fn edit_skill(
    state: State<'_, Arc<AppState>>,
    name: String,
    text: String,
) -> Result<Skill> {
    state.edit_skill(&name, &text).await
}

/// Turns the org's skill `name` on or off.
#[tauri::command]
pub async fn enable_skill(
    state: State<'_, Arc<AppState>>,
    name: String,
    enabled: bool,
) -> Result<Skill> {
    state.enable_skill(&name, enabled).await
}

/// Forgets the org's skill `name`, its files with it.
#[tauri::command]
pub async fn remove_skill(state: State<'_, Arc<AppState>>, name: String) -> Result<()> {
    state.remove_skill(&name).await
}
