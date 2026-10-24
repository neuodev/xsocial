//! The actions on the org's library of images, videos and files (docs/content.md, §4.3), each
//! saying what it is for (its purpose: the org's `content`, its `design-system`, or someone
//! else's `reference`) and when it first shipped. Each lives once, here, on `AppState`; the
//! window's commands (commands/assets.rs) and the MCP tools (mcp/assets.rs) are thin wrappers
//! over them, and the window reads an asset's bytes through `xsocial://` (src/protocol.rs).
//!
//! A file comes from disk (picked or dropped: read here, natively), from the window as bytes
//! (pasted), or from a web address (fetched here). Each goes to the API as it is, up to 100 MB.

use std::path::Path;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use xsocial_core::assets::{
    Asset, AssetChange, AssetPage, Kind, MAX_BYTES, Purpose, Source, mime_of,
};

use super::{AppState, Error};
use crate::cloud::Fetched;
use crate::images::{self, Picture};
use crate::remote::assets::{AssetFilter, NewAsset};

/// The most assets a page holds: a screen of the library, or what Claude reads at once.
pub const MAX_ASSETS_PAGE: u32 = 100;

/// How long fetching a file from the web may take, up to 100 MB.
const FETCH_TIMEOUT: Duration = Duration::from_secs(300);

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

    /// Adds the file at `path` (picked or dropped) to the library for `purpose`, its type by its
    /// name's extension, with `note` if given.
    pub async fn add_asset_file(
        &self,
        path: &Path,
        purpose: Purpose,
        note: Option<String>,
    ) -> Result<Asset, Error> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .ok_or_else(|| Error(format!("{} isn't a file", path.display())))?;
        let size = tokio::fs::metadata(path)
            .await
            .map_err(|error| Error(format!("{name} can't be read: {error}")))?
            .len();
        within_limit(&name, size)?;
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| Error(format!("{name} can't be read: {error}")))?;
        let asset = NewAsset {
            mime: mime_of(&name).to_string(),
            name,
            purpose,
            source: Source::Upload,
            source_url: None,
            bytes,
        };
        self.add_asset(asset, note).await
    }

    /// Adds a file the window sends as bytes (pasted) to the library for `purpose`.
    pub async fn add_asset_bytes(&self, pasted: Pasted, purpose: Purpose) -> Result<Asset, Error> {
        within_limit(&pasted.name, pasted.bytes.len() as u64)?;
        let asset = NewAsset {
            name: pasted.name,
            mime: pasted.mime,
            purpose,
            source: Source::Upload,
            source_url: None,
            bytes: pasted.bytes,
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
        let address = url::Url::parse(url.trim())
            .ok()
            .filter(|address| matches!(address.scheme(), "http" | "https"))
            .ok_or_else(|| Error(format!("{url} isn't a web address")))?;
        let name = name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| named_after(&address));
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
            within_limit(&name, size)?;
        }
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
        within_limit(&name, bytes.len() as u64)?;
        let asset = NewAsset {
            name,
            mime,
            purpose,
            source: Source::Url,
            source_url: Some(address.to_string()),
            bytes: bytes.to_vec(),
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
        (self.notify)();
        Ok(changed)
    }

    /// Forgets the asset `id`, its bytes with it; false when there was none.
    pub async fn remove_asset(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_asset(id).await?;
        (self.notify)();
        Ok(removed)
    }

    /// The bytes of the asset `id`, whole or those `range` asks: what the window's `xsocial://`
    /// address serves (src/protocol.rs).
    pub async fn asset_file(&self, id: &str, range: Option<&str>) -> Result<Fetched, Error> {
        self.account.remote()?.asset_file(id, range).await
    }

    /// The asset `id`, and its picture for Claude to look at: an image of a type Claude reads,
    /// up to 5 MB. A video or a file has none to show; its name, note and alt text say what it is.
    pub async fn view_asset(&self, id: &str) -> Result<(Asset, Picture), Error> {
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
        (self.notify)();
        Ok(added)
    }
}

/// Why a file of `size` bytes named `name` can't be added: over 100 MB.
fn within_limit(name: &str, size: u64) -> Result<(), Error> {
    if size > MAX_BYTES {
        return Err(Error(format!(
            "{name} is {} MB: a file is at most 100 MB",
            size.div_ceil(1024 * 1024)
        )));
    }
    Ok(())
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
    fn refuses_a_file_over_100_mb() {
        assert!(within_limit("a.mp4", MAX_BYTES).is_ok());
        assert_eq!(
            within_limit("a.mp4", MAX_BYTES + 1),
            Err(Error(
                "a.mp4 is 101 MB: a file is at most 100 MB".to_string()
            ))
        );
    }
}
