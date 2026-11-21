//! The actions on the org's library of images, videos and files (docs/content.md, §4.3), each
//! saying what it is for (its purpose: the org's `content`, its `design-system`, or someone
//! else's `reference`) and when it first shipped. Each lives once, here, on `AppState`; the
//! window's commands (commands/assets.rs) and the MCP tools (mcp/assets.rs) are thin wrappers
//! over them, and the window reads an asset's bytes through `xsocial://` (src/protocol.rs).
//!
//! A file comes from disk (picked or dropped: read here, natively), from the window as bytes
//! (pasted), or from a web address (fetched here). Each goes to the API as it is, up to 1 GB
//! (one fetched, 100 MB), in parts past 100 MB, and comes back the same way: shown in the
//! window through `xsocial://`, or saved into the user's Downloads folder
//! ([`AppState::download_asset`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use xsocial_core::assets::{
    Asset, AssetChange, AssetPage, Kind, MAX_BYTES, MAX_REQUEST_BYTES, Purpose, Source, mime_of,
};

use super::{AppState, Error, Topic};
use crate::cloud::Fetched;
use crate::images::{self, Picture};
use crate::remote::assets::{AssetFilter, AssetLink, FileBytes, NewAsset};

/// The most assets a page holds: a screen of the library, or what Claude reads at once.
pub const MAX_ASSETS_PAGE: u32 = 100;

/// How long fetching a file from the web may take, up to 100 MB.
const FETCH_TIMEOUT: Duration = Duration::from_secs(300);

/// The bytes in a megabyte, as sizes are told the user.
const MEGABYTE: u64 = 1024 * 1024;

/// The largest image Claude looks at, in bytes, as the Anthropic API takes it.
const MAX_VIEWED: usize = 5 * 1024 * 1024;

/// A file of the user's to add, as the window sends a pasted one: its name, its type, and its
/// bytes.
pub struct Pasted {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

impl AppState {
    /// Up to `limit` (at most [`MAX_ASSETS_PAGE`]) of the org's assets that `filter` keeps, the
    /// latest added first, from the asset `from` on (the previous page's `next`).
    pub async fn assets(
        &self,
        filter: &AssetFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<AssetPage, Error> {
        let limit = limit.clamp(1, MAX_ASSETS_PAGE);
        self.account.remote()?.assets(filter, from, limit).await
    }

    /// The org's asset `id`.
    pub async fn asset(&self, id: &str) -> Result<Asset, Error> {
        self.find_asset(id).await?.ok_or_else(no_such_asset)
    }

    /// The org's asset `id`; `None` when it has none (removed): what an idea's embed shows as
    /// gone, rather than as a failure.
    pub async fn find_asset(&self, id: &str) -> Result<Option<Asset>, Error> {
        self.account.remote()?.asset(id).await
    }

    /// A link to the file of the asset `id` needing no session, for 12 hours: what the window's
    /// video player streams, as it can't send the session.
    pub async fn asset_link(&self, id: &str) -> Result<AssetLink, Error> {
        self.account
            .remote()?
            .asset_link(id)
            .await?
            .ok_or_else(no_such_asset)
    }

    /// Adds the file at `path` (picked or dropped) to the library for `purpose`, its type by its
    /// name's extension, with `note` if given.
    pub async fn add_asset_file(
        &self,
        path: &Path,
        purpose: Purpose,
        note: Option<String>,
    ) -> Result<Asset, Error> {
        // Its name, then its size, refused past 1 GB before a byte is read.
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .ok_or_else(|| Error(format!("{} isn't a file", path.display())))?;
        let size = tokio::fs::metadata(path)
            .await
            .map_err(|error| Error(format!("{name} can't be read: {error}")))?
            .len();
        within_limit(&name, size, MAX_BYTES)?;

        // Its bytes, read from disk as they are sent (a part at a time past 100 MB), typed by its
        // extension ("team.png" → image/png).
        let asset = NewAsset {
            mime: mime_of(&name).to_string(),
            name,
            purpose,
            source: Source::Upload,
            source_url: None,
            bytes: FileBytes::Disk {
                path: path.to_path_buf(),
                size,
            },
        };
        self.add_asset(asset, note).await
    }

    /// Adds a file the window sends as bytes (pasted) to the library for `purpose`.
    pub async fn add_asset_bytes(&self, pasted: Pasted, purpose: Purpose) -> Result<Asset, Error> {
        within_limit(&pasted.name, pasted.bytes.len() as u64, MAX_BYTES)?;
        let asset = NewAsset {
            name: pasted.name,
            mime: pasted.mime,
            purpose,
            source: Source::Upload,
            source_url: None,
            bytes: FileBytes::Held(pasted.bytes),
        };
        self.add_asset(asset, None).await
    }

    /// Fetches the file at the web address `url` and adds it to the library for `purpose`,
    /// named `name` or as its address ends, its type as the site gives it (or by its name), with
    /// `note` if given.
    pub async fn add_asset_url(
        &self,
        url: &str,
        purpose: Purpose,
        name: Option<String>,
        note: Option<String>,
    ) -> Result<Asset, Error> {
        // A web address only, and the name to keep it by: the one given, else its address's
        // last part ("…/team%20photo.png" → "team photo.png").
        let address = url::Url::parse(url.trim())
            .ok()
            .filter(|address| matches!(address.scheme(), "http" | "https"))
            .ok_or_else(|| Error(format!("{url} isn't a web address")))?;
        let name = name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| named_after(&address));

        // Fetched, refused past 100 MB as soon as the site says its size, and again once read
        // (a site may say none): held whole, and sent in one request, as a fetched file.
        let client = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .build()
            .map_err(|error| Error(format!("can't fetch {url}: {error}")))?;
        let response = client
            .get(address.clone())
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| Error(format!("can't fetch {url}: {error}")))?;
        if let Some(size) = response.content_length() {
            within_limit(&name, size, MAX_REQUEST_BYTES)?;
        }
        // Its type as the site says it, without its parameters ("text/html; charset=utf-8" →
        // "text/html"), else by its name.
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| value.contains('/'))
            .unwrap_or_else(|| mime_of(&name).to_string());
        let bytes = response
            .bytes()
            .await
            .map_err(|error| Error(format!("{url} was cut short: {error}")))?;
        within_limit(&name, bytes.len() as u64, MAX_REQUEST_BYTES)?;
        let asset = NewAsset {
            name,
            mime,
            purpose,
            source: Source::Url,
            source_url: Some(address.to_string()),
            bytes: FileBytes::Held(bytes.to_vec()),
        };
        self.add_asset(asset, note).await
    }

    /// Changes what `change` gives of the asset `id`, each part in place of what it had.
    pub async fn update_asset(&self, id: &str, change: &AssetChange) -> Result<Asset, Error> {
        let changed = self
            .account
            .remote()?
            .update_asset(id, change)
            .await?
            .ok_or_else(no_such_asset)?;
        (self.notify)(&[Topic::Assets]);
        Ok(changed)
    }

    /// Forgets the asset `id`, its bytes with it; false when there was none.
    pub async fn remove_asset(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_asset(id).await?;
        (self.notify)(&[Topic::Assets]);
        Ok(removed)
    }

    /// The bytes of the asset `id`, whole or those `range` asks: what the window's `xsocial://`
    /// address serves (src/protocol.rs). A part (a video player's, a few bytes at a time) is cut
    /// from the asset's blocks, each asked of the API once (state/blocks.rs); a whole file (an
    /// image) is asked as it is.
    pub async fn asset_file(&self, id: &str, range: Option<&str>) -> Result<Fetched, Error> {
        let remote = self.account.remote()?;
        let Some(range) = range else {
            return remote.asset_file(id, None).await;
        };
        let fetch = |part: String| {
            let remote = &remote;
            async move { remote.asset_file(id, Some(&part)).await }
        };
        self.blocks.read(id, range, fetch).await
    }

    /// Saves the asset `id` into the user's Downloads folder under its name or, when a file of
    /// that name is there already, the first free one after it ("deck (1).pdf"); the path it
    /// was saved to. Refused for an unknown id, or a folder that can't be written.
    pub async fn download_asset(&self, id: &str) -> Result<PathBuf, Error> {
        // What it is and its bytes, whole, asked at once.
        let (asset, fetched) = tokio::try_join!(self.asset(id), self.asset_file(id, None))?;

        // Its place in Downloads (made, should it be missing), by a name no file there has yet,
        // written at once.
        let folder = self.extension.downloads();
        let unsaved = |error: std::io::Error| {
            Error(format!(
                "could not save {} to {}: {error}",
                asset.name,
                folder.display()
            ))
        };
        tokio::fs::create_dir_all(folder).await.map_err(unsaved)?;
        let name = free_name(&saveable(&asset.name), |name| folder.join(name).exists());
        let path = folder.join(name);
        tokio::fs::write(&path, &fetched.bytes)
            .await
            .map_err(unsaved)?;
        Ok(path)
    }

    /// The asset `id`, and its picture for Claude to look at: an image of a type Claude reads,
    /// up to 5 MB. A video or a file has none to show; its name, note and alt text say what it is.
    pub async fn view_asset(&self, id: &str) -> Result<(Asset, Picture), Error> {
        // Refused before its bytes are fetched: not an image, a type Claude can't read, or over
        // 5 MB (a 6 MB photo is "6 MB", rounded up).
        let asset = self.asset(id).await?;
        if asset.kind != Kind::Image {
            return Err(Error(format!(
                "{} is a {}: only an image can be looked at; its name, note and alt text say \
                 what it is",
                asset.name,
                asset.kind.as_str()
            )));
        }
        let media_type = images::media_type(&asset.mime).ok_or_else(|| {
            Error(format!(
                "{} is {}: Claude looks at JPEG, PNG, GIF and WebP images",
                asset.name, asset.mime
            ))
        })?;
        if asset.bytes as usize > MAX_VIEWED {
            return Err(Error(format!(
                "{} is {} MB: Claude looks at images up to 5 MB",
                asset.name,
                (asset.bytes as usize).div_ceil(1024 * 1024)
            )));
        }
        // Its bytes, in base64, as the Anthropic API takes an image.
        let fetched = self.asset_file(id, None).await?;
        let picture = Picture {
            media_type,
            data: STANDARD.encode(&fetched.bytes),
        };
        Ok((asset, picture))
    }

    /// Adds `asset`, then writes `note` on it if given; the asset as it stands.
    async fn add_asset(&self, asset: NewAsset, note: Option<String>) -> Result<Asset, Error> {
        let remote = self.account.remote()?;
        let added = remote.add_asset(asset).await?;
        // The note written after, as the upload carries the bytes alone; a blank one is none.
        let added = match note.filter(|note| !note.trim().is_empty()) {
            None => added,
            Some(note) => {
                let change = AssetChange {
                    note: Some(Some(note)),
                    ..AssetChange::default()
                };
                remote
                    .update_asset(&added.id, &change)
                    .await?
                    .ok_or_else(no_such_asset)?
            }
        };
        (self.notify)(&[Topic::Assets]);
        Ok(added)
    }
}

/// Why a file of `size` bytes named `name` can't be added: over `limit`, 1 GB for one from disk
/// or the window ([`MAX_BYTES`]), 100 MB for one fetched from the web, held whole
/// ([`MAX_REQUEST_BYTES`]): "a.mp4 is 1025 MB: a file is at most 1024 MB".
fn within_limit(name: &str, size: u64, limit: u64) -> Result<(), Error> {
    if size > limit {
        return Err(Error(format!(
            "{name} is {} MB: a file is at most {} MB",
            size.div_ceil(MEGABYTE),
            limit / MEGABYTE
        )));
    }
    Ok(())
}

/// An asset's name as a file's in one folder: each character that would name another folder or
/// a drive (`/`, `\`, `:`) a dash, and "download" for a name left with nothing.
///
/// | name               | saved as          |
/// | ------------------ | ----------------- |
/// | `deck.pdf`         | `deck.pdf`        |
/// | `../notes.txt`     | `..-notes.txt`    |
/// | `Q3: plan.pdf`     | `Q3- plan.pdf`    |
/// | `  `               | `download`        |
fn saveable(name: &str) -> String {
    let safe: String = name
        .trim()
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' => '-',
            other => other,
        })
        .collect();
    if safe.is_empty() || safe == "." || safe == ".." {
        return "download".to_string();
    }
    safe
}

/// `name`, or, when `taken` says a file has it, the first `stem (n).extension` none has, counting
/// from 1; a name without an extension (or one starting with a dot) is numbered at its end.
///
/// | name          | taken                         | free             |
/// | ------------- | ----------------------------- | ---------------- |
/// | `deck.pdf`    | none                          | `deck.pdf`       |
/// | `deck.pdf`    | `deck.pdf`                    | `deck (1).pdf`   |
/// | `deck.pdf`    | `deck.pdf`, `deck (1).pdf`    | `deck (2).pdf`   |
/// | `notes`       | `notes`                       | `notes (1)`      |
/// | `.env`        | `.env`                        | `.env (1)`       |
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    // Where the extension starts: at the last dot, unless it is the first character (".env").
    let (stem, extension) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (1..)
        .map(|n| format!("{stem} ({n}){extension}"))
        .find(|numbered| !taken(numbered))
        .unwrap_or_else(|| name.to_string())
}

/// A file's name from the address it was fetched at: its last part, decoded, or else its site.
///
/// | address                                   | name                 |
/// | ----------------------------------------- | -------------------- |
/// | `https://acme.com/media/team%20photo.png` | `team photo.png`     |
/// | `https://acme.com/`                       | `acme.com`           |
fn named_after(address: &url::Url) -> String {
    let last = address
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|last| !last.is_empty())
        .map(percent_decoded);
    last.unwrap_or_else(|| address.host_str().unwrap_or("download").to_string())
}

/// `text` with its `%XX` escapes decoded, as UTF-8 (lossily): "team%20photo.png" →
/// "team photo.png".
pub(crate) fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        // A "%" and two hex digits are one byte ("%20" → 0x20, a space); anything else, itself
        // ("%zz" stays "%zz").
        let escaped = bytes
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'%')
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn no_such_asset() -> Error {
    Error("there is no such asset: list_assets gives the library's".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_fetched_file_after_its_address() {
        let named = |url: &str| named_after(&url::Url::parse(url).unwrap());
        assert_eq!(
            named("https://acme.com/media/team%20photo.png"),
            "team photo.png"
        );
        assert_eq!(named("https://acme.com/"), "acme.com");
        assert_eq!(named("https://acme.com/a%zz.png"), "a%zz.png");
    }

    #[test]
    fn saves_a_download_under_a_name_of_its_own_in_the_folder() {
        assert_eq!(saveable("deck.pdf"), "deck.pdf");
        assert_eq!(saveable("../notes.txt"), "..-notes.txt");
        assert_eq!(saveable("Q3: plan.pdf"), "Q3- plan.pdf");
        assert_eq!(saveable("  "), "download");
        assert_eq!(saveable(".."), "download");

        let held = ["deck.pdf", "deck (1).pdf", "notes", ".env"];
        let taken = |name: &str| held.contains(&name);
        assert_eq!(free_name("pitch.pdf", taken), "pitch.pdf");
        assert_eq!(free_name("deck.pdf", taken), "deck (2).pdf");
        assert_eq!(free_name("notes", taken), "notes (1)");
        assert_eq!(free_name(".env", taken), ".env (1)");
    }

    // The user downloads a PDF of the library twice: the first keeps its name, the second is
    // numbered beside it, each holding the file's bytes; an unknown asset is refused.
    #[tokio::test]
    async fn downloads_a_file_of_the_library_beside_any_of_its_name() {
        let (app, _) = crate::state::tests::cloud_app().await;
        let pasted = Pasted {
            name: "deck.pdf".to_string(),
            mime: "application/pdf".to_string(),
            bytes: b"%PDF-1.7".to_vec(),
        };
        let asset = app
            .add_asset_bytes(pasted, Purpose::Reference)
            .await
            .unwrap();

        let first = app.download_asset(&asset.id).await.unwrap();
        let second = app.download_asset(&asset.id).await.unwrap();

        assert_eq!(first.file_name().unwrap(), "deck.pdf");
        assert_eq!(second.file_name().unwrap(), "deck (1).pdf");
        assert_eq!(std::fs::read(&second).unwrap(), b"%PDF-1.7");
        assert!(app.download_asset("nope").await.is_err());
    }

    #[test]
    fn refuses_a_file_over_its_limit() {
        assert!(within_limit("a.mp4", MAX_BYTES, MAX_BYTES).is_ok());
        assert_eq!(
            within_limit("a.mp4", MAX_BYTES + 1, MAX_BYTES),
            Err(Error(
                "a.mp4 is 1025 MB: a file is at most 1024 MB".to_string()
            ))
        );
        assert_eq!(
            within_limit("a.mp4", MAX_REQUEST_BYTES + 1, MAX_REQUEST_BYTES),
            Err(Error(
                "a.mp4 is 101 MB: a file is at most 100 MB".to_string()
            ))
        );
    }
}
