//! The window's commands on the org's library of images, videos and files: thin wrappers over
//! `AppState`'s actions (state/assets.rs), which the MCP tools wrap too (mcp/assets.rs). The
//! window calls them through `api.ts`, and shows an asset through `xsocial://` (src/protocol.rs).
//!
//! A file picked opens the system's picker from here, so its path never passes through the
//! window; one pasted or dropped comes from the window as its bytes ([`add_asset_bytes`],
//! read by [`pasted_of`], as an image dropped on Refs is).

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use xsocial_core::assets::{Asset, AssetChange, AssetPage, Purpose, mime_of};

use super::Result;
use crate::remote::assets::{AssetFilter, AssetLink};
use crate::state::assets::{Pasted, percent_decoded};
use crate::state::transfers::{Report, Sent, Upload, Uploaded};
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

/// A link to an asset's file needing no session, for 12 hours: what a video plays from.
#[tauri::command]
pub async fn asset_link(state: State<'_, Arc<AppState>>, id: String) -> Result<AssetLink> {
    state.asset_link(&id).await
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
    // A file that fails doesn't stop the rest; it is named after.
    let mut added = Vec::new();
    let mut failed = Vec::new();
    for path in picked_paths(&app, media).await {
        match state.add_asset_file(&path, purpose, None).await {
            Ok(asset) => added.push(asset),
            Err(error) => failed.push(error.0),
        }
    }
    if failed.is_empty() {
        return Ok(added);
    }
    Err(Error(not_added(&failed, added.len())))
}

/// Why each file failed, then how many others were added: "… The other 2 were added."
fn not_added(failed: &[String], added: usize) -> String {
    let why = failed.join(". ");
    match added {
        0 => why,
        1 => format!("{why}. The other one was added."),
        count => format!("{why}. The other {count} were added."),
    }
}

/// Carries an upload's progress (state/transfers.rs, `Sent`).
const UPLOAD_PROGRESS: &str = "upload-progress";

/// A picked file, for the window's row before it uploads; `bytes` is 0 when unreadable.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chosen {
    token: String,
    name: String,
    mime: String,
    bytes: u64,
}

/// Opens the system's picker and answers with the files chosen, unread, each uploaded later by
/// its token.
#[tauri::command]
pub async fn choose_files(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    media: bool,
) -> Result<Vec<Chosen>> {
    let mut chosen = Vec::new();
    for path in picked_paths(&app, media).await {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = tokio::fs::metadata(&path)
            .await
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        chosen.push(Chosen {
            mime: mime_of(&name).to_string(),
            name,
            bytes,
            token: state.choose_upload(path),
        });
    }
    Ok(chosen)
}

/// Uploads a file from [`choose_files`], reporting its progress.
#[tauri::command]
pub async fn add_chosen_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    token: String,
    purpose: Purpose,
) -> Result<Uploaded> {
    let upload = Upload {
        id: token,
        purpose,
        report: reporter(app),
    };
    Ok(state.upload_chosen(upload).await)
}

/// [`add_asset_bytes`] under the window's id (`x-upload`), reporting its progress.
#[tauri::command]
pub async fn upload_asset_bytes(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: Request<'_>,
) -> Result<Uploaded> {
    let upload = Upload {
        id: header_of(&request, "x-upload")?,
        purpose: purpose_of(&request)?,
        report: reporter(app),
    };
    let pasted = pasted_of(&request)?;
    Ok(state.upload_pasted(pasted, upload).await)
}

#[tauri::command]
pub fn cancel_upload(state: State<'_, Arc<AppState>>, id: String) -> bool {
    state.cancel_upload(&id)
}

/// Emits `upload-progress`; one missed while the window closes is harmless.
fn reporter(app: AppHandle) -> Report {
    Arc::new(move |sent: Sent| {
        let _ = app.emit(UPLOAD_PROGRESS, sent);
    })
}

/// The files chosen in the system's picker (images and videos only for `media`); none when
/// cancelled.
async fn picked_paths(app: &AppHandle, media: bool) -> Vec<PathBuf> {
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
    let files = picked.await.ok().flatten().unwrap_or_default();
    files
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .collect()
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
    let pasted = pasted_of(&request)?;
    state.add_asset_bytes(pasted, purpose_of(&request)?).await
}

/// A call's `x-purpose` header.
fn purpose_of(request: &Request<'_>) -> Result<Purpose> {
    serde_json::from_value(serde_json::Value::String(header_of(request, "x-purpose")?))
        .map_err(|_| Error("its purpose is content, design-system or reference".to_string()))
}

/// The file a call sends as its raw body, named and typed by its `x-name` (URI-encoded) and
/// `x-mime` headers, as the window sends one pasted or dropped (here, and on Refs:
/// commands/refs.rs). Refused for a body that isn't raw bytes, or no name.
///
/// `x-name: team%20photo.png`, `x-mime: ""` → "team photo.png", image/png (by its extension)
pub(super) fn pasted_of(request: &Request<'_>) -> Result<Pasted> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(Error(
            "send the file's bytes as the call's body".to_string(),
        ));
    };
    let name = percent_decoded(&header_of(request, "x-name")?);
    // A file the system knows no type for comes with an empty one: its name's extension says.
    let mime = header_of(request, "x-mime")
        .ok()
        .filter(|mime| !mime.is_empty())
        .unwrap_or_else(|| mime_of(&name).to_string());
    Ok(Pasted {
        name,
        mime,
        bytes: bytes.clone(),
    })
}

/// The header `name` of a call, as text; refused, naming it, when it isn't there.
fn header_of(request: &Request<'_>, name: &str) -> Result<String> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .ok_or_else(|| Error(format!("say the file's {name}")))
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

/// Saves the asset `id` into the user's Downloads folder, under a name of its own there
/// ("deck (1).pdf" when "deck.pdf" is taken); the path it was saved to, for the window to say.
#[tauri::command]
pub async fn download_asset(state: State<'_, Arc<AppState>>, id: String) -> Result<String> {
    let path = state.download_asset(&id).await?;
    Ok(path.to_string_lossy().into_owned())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_files_not_added_and_counts_those_that_were() {
        let failed = ["deck.pdf can't be read".to_string()];
        assert_eq!(not_added(&failed, 0), "deck.pdf can't be read");
        assert_eq!(
            not_added(&failed, 1),
            "deck.pdf can't be read. The other one was added."
        );
        assert_eq!(
            not_added(&failed, 2),
            "deck.pdf can't be read. The other 2 were added."
        );
    }
}
