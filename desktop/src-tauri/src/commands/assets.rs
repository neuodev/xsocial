//! The window's commands on the org's library of images, videos and files: thin wrappers over
//! `AppState`'s actions (state/assets.rs), which the MCP tools wrap too (mcp/assets.rs). The
//! window calls them through `api.ts`, and shows an asset through `xsocial://` (src/protocol.rs).
//!
//! A file picked opens the system's picker from here, so its path never passes through the
//! window; one pasted or dropped comes from the window as its bytes ([`add_asset_bytes`]).

use std::sync::Arc;

use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use xsocial_core::assets::{Asset, AssetChange, AssetPage, Purpose, mime_of};

use super::Result;
use crate::remote::assets::AssetFilter;
use crate::state::assets::{Pasted, percent_decoded};
use crate::state::{AppState, Error};

/// How many assets a page of the library holds.
const ASSETS_PAGE: u32 = 50;

/// A page of the assets `filter` keeps, from the asset `from` on.
#[tauri::command]
pub async fn assets(
    state: State<'_, Arc<AppState>>,
    filter: AssetFilter,
    from: Option<String>,
) -> Result<AssetPage> {
    state.assets(&filter, from.as_deref(), ASSETS_PAGE).await
}

/// One asset: what an idea's embed shows of it (its kind, name, type and size); `None` once
/// it is removed.
#[tauri::command]
pub async fn asset(state: State<'_, Arc<AppState>>, id: String) -> Result<Option<Asset>> {
    state.find_asset(&id).await
}

/// Opens the system's file picker, for images and videos (`media`) or any file, and adds the
/// files chosen to the library for `purpose`, in order; none when the user cancelled.
#[tauri::command]
pub async fn pick_assets(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    purpose: Purpose,
    media: bool,
) -> Result<Vec<Asset>> {
    let (chosen, picked) = tokio::sync::oneshot::channel();
    let mut picker = app.dialog().file().set_title("Add to your library");
    if media {
        picker = picker.add_filter(
            "Images and videos",
            &[
                "png", "jpg", "jpeg", "gif", "webp", "avif", "heic", "svg", "mp4", "m4v", "mov",
                "webm",
            ],
        );
    }
    picker.pick_files(move |files| {
        let _ = chosen.send(files);
    });
    // A dropped sender (the picker closed some other way) counts as cancelled.
    let Some(files) = picked.await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let mut added = Vec::with_capacity(files.len());
    for file in files {
        let path = file
            .into_path()
            .map_err(|error| Error(format!("could not use that file: {error}")))?;
        added.push(state.add_asset_file(&path, purpose, None).await?);
    }
    Ok(added)
}

/// Adds a file the window pasted or dropped to the library: its bytes as the call's raw body,
/// its name (URI-encoded, as a header holds only ASCII), type (empty when the system knows
/// none) and purpose as headers:
///
/// ```text
/// invoke("add_asset_bytes", bytes, { headers: { "x-name": "team%20photo.png",
///                                               "x-mime": "image/png", "x-purpose": "content" } })
/// ```
#[tauri::command]
pub async fn add_asset_bytes(
    state: State<'_, Arc<AppState>>,
    request: Request<'_>,
) -> Result<Asset> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(Error(
            "send the file's bytes as the call's body".to_string(),
        ));
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| Error(format!("say the file's {name}")))
    };
    let purpose: Purpose = serde_json::from_value(serde_json::Value::String(header("x-purpose")?))
        .map_err(|_| Error("its purpose is content, design-system or reference".to_string()))?;
    let name = percent_decoded(&header("x-name")?);
    // A file the system knows no type for comes with an empty one: its name's extension says.
    let mime = header("x-mime")
        .ok()
        .filter(|mime| !mime.is_empty())
        .unwrap_or_else(|| mime_of(&name).to_string());
    let pasted = Pasted {
        name,
        mime,
        bytes: bytes.clone(),
    };
    state.add_asset_bytes(pasted, purpose).await
}

/// Fetches the file at the web address `url` and adds it to the library for `purpose`.
#[tauri::command]
pub async fn add_asset_url(
    state: State<'_, Arc<AppState>>,
    url: String,
    purpose: Purpose,
) -> Result<Asset> {
    state.add_asset_url(&url, purpose, None, None).await
}

/// Changes what `change` gives of the asset `id`: its name, purpose, shipped or not, note, alt
/// text or tags.
#[tauri::command]
pub async fn update_asset(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: AssetChange,
) -> Result<Asset> {
    state.update_asset(&id, &change).await
}

/// Forgets the asset `id`, its bytes with it.
#[tauri::command]
pub async fn remove_asset(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_asset(&id).await
}
