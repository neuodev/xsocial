//! The org's library of images, videos and files on the API (api/src/assets.rs): the org's, so
//! any member reads and changes any of it. Each asset says what it is for (its `purpose`) and
//! when it first shipped. The answers are packages/core's (`assets`), as the API writes them;
//! what the app asks with is here ([`AssetFilter`], [`NewAsset`]), the shapes the window's
//! commands and the MCP tools take too.

use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use reqwest::Method;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::to_value;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use xsocial_core::assets::{
    Asset, AssetChange, AssetPage, FileLink, Kind, MAX_REQUEST_BYTES, NewUpload, PART_BYTES,
    Purpose, SentPart, Source, StartedUpload, UploadEnd, parts_of,
};

use crate::cloud::{Fetched, FileUpload, OnSent, Refused, segment};
use crate::remote::{Remote, query};
use crate::state::Error;

/// The type a part of a file is sent as: bytes alone, the file's own type given when it began.
const PART_MIME: &str = "application/octet-stream";

/// Which assets a page keeps: those that hold every one given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetFilter {
    /// Only images, videos or files.
    #[serde(default)]
    pub kind: Option<Kind>,
    /// Only those for this purpose: `content` (the org's own, made to be posted),
    /// `design-system` (the org's brand: logos, colours, fonts, templates, to follow) or
    /// `reference` (someone else's, kept to learn from, never posted).
    #[serde(default)]
    pub purpose: Option<Purpose>,
    /// Only those that went out in the org's published posts (true), or those that haven't
    /// (false): what the org ships looks like the first.
    #[serde(default)]
    pub shipped: Option<bool>,
    /// Only those with this content tag (an id from list_content_tags).
    #[serde(default)]
    pub tag: Option<String>,
    /// Only those holding every one of these words in their name, note or alt text.
    #[serde(default)]
    pub search: Option<String>,
}

/// A file to add to the library: its name, its type, what it is for, where it came from. One over
/// 100 MB goes in parts, as an upload: a file fetched from the web stays under it (state/assets.rs).
#[derive(Debug, Clone, PartialEq)]
pub struct NewAsset {
    /// "team.png".
    pub name: String,
    /// "image/png".
    pub mime: String,
    pub purpose: Purpose,
    pub source: Source,
    /// The address it was fetched from, for a `url` source.
    pub source_url: Option<String>,
    pub bytes: FileBytes,
}

/// Where the bytes of a file to add are.
#[derive(Debug, Clone, PartialEq)]
pub enum FileBytes {
    /// Held already: dropped or pasted in the window, or fetched from the web.
    Held(Vec<u8>),
    /// On disk (picked), read a part at a time as it is sent, so a 1 GB video never sits whole
    /// in memory. Its size as the disk said when it was picked.
    Disk { path: PathBuf, size: u64 },
}

impl FileBytes {
    /// How many bytes the file has.
    pub fn size(&self) -> u64 {
        match self {
            Self::Held(bytes) => bytes.len() as u64,
            Self::Disk { size, .. } => *size,
        }
    }

    /// Up to `length` bytes from byte `start` on: a part. Part 3 of a 144 MB file, from 100 MB,
    /// asking 50 → the last 44 MB.
    async fn part(&self, start: u64, length: u64) -> std::io::Result<Vec<u8>> {
        match self {
            Self::Held(bytes) => {
                let end = (start + length).min(bytes.len() as u64);
                let part = bytes.get(start as usize..end as usize).unwrap_or_default();
                Ok(part.to_vec())
            }
            Self::Disk { path, .. } => {
                let mut file = tokio::fs::File::open(path).await?;
                file.seek(SeekFrom::Start(start)).await?;
                let mut part = Vec::new();
                file.take(length).read_to_end(&mut part).await?;
                Ok(part)
            }
        }
    }

    /// The whole file, for one sent in one request.
    async fn whole(self) -> std::io::Result<Vec<u8>> {
        match self {
            Self::Held(bytes) => Ok(bytes),
            Self::Disk { path, .. } => tokio::fs::read(path).await,
        }
    }
}

/// Why a file wasn't added: the API refused it (or couldn't be reached), or its bytes couldn't
/// be read from disk (moved, deleted), saying why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotUploaded {
    Refused(Refused),
    Unreadable(String),
}

impl From<Refused> for NotUploaded {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}

/// A link to an asset's file needing no session, which a video player streams and anyone holding
/// it opens until it expires: `{ "url": "https://api…/v1/orgs/o-1/assets/a-1/file?expires=…",
/// "expires": 1767229200000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssetLink {
    pub url: String,
    /// When it stops opening the file, in milliseconds since the epoch.
    pub expires: i64,
}

impl Remote {
    /// Up to `limit` of the org's assets that `filter` keeps, the latest added first, from the
    /// asset `from` on (the previous page's `next`).
    pub async fn assets(
        &self,
        filter: &AssetFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<AssetPage, Error> {
        self.get(&query(
            "/assets",
            &[
                ("kind", filter.kind.map(|kind| kind.as_str().to_string())),
                (
                    "purpose",
                    filter.purpose.map(|purpose| purpose.as_str().to_string()),
                ),
                ("shipped", filter.shipped.map(|shipped| shipped.to_string())),
                ("tag", filter.tag.clone()),
                ("search", filter.search.clone()),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's asset `id`; `None` when it has none.
    pub async fn asset(&self, id: &str) -> Result<Option<Asset>, Error> {
        self.maybe(&format!("/assets/{}", segment(id))).await
    }

    /// A link to the file of the org's asset `id`, good for as long as the API says (12 hours);
    /// `None` when it has none. The API answers its path, read here from the API's address.
    pub async fn asset_link(&self, id: &str) -> Result<Option<AssetLink>, Error> {
        let link: Option<FileLink> = self.maybe(&format!("/assets/{}/link", segment(id))).await?;
        Ok(link.map(|link| AssetLink {
            url: self.account.cloud().url_of(&link.path),
            expires: link.expires,
        }))
    }

    /// Adds `asset` to the org's library, its bytes sent as they are; the asset.
    pub async fn add_asset(&self, asset: NewAsset) -> Result<Asset, Error> {
        let name = asset.name.clone();
        match self.send_asset(asset, None).await {
            Ok(added) => Ok(added),
            Err(NotUploaded::Refused(refused)) => self.account.checked(Err(refused)),
            Err(NotUploaded::Unreadable(why)) => Err(Error(format!("{name} can't be read: {why}"))),
        }
    }

    /// [`Remote::add_asset`] reporting progress, keeping the API's refusal for the window to word.
    pub async fn upload_asset(
        &self,
        asset: NewAsset,
        on_sent: OnSent,
    ) -> Result<Asset, NotUploaded> {
        let sent = self.send_asset(asset, Some(on_sent)).await;
        // The session ended: forgotten, as every call does (`Remote::checked`).
        if let Err(NotUploaded::Refused(Refused::SignedOut(_))) = &sent {
            self.account.forget_session();
        }
        sent
    }

    /// Sends `asset` in one request up to 100 MB, else in parts, `on_sent` told the bytes sent
    /// of the whole file as they go.
    async fn send_asset(
        &self,
        asset: NewAsset,
        on_sent: Option<OnSent>,
    ) -> Result<Asset, NotUploaded> {
        if asset.bytes.size() > MAX_REQUEST_BYTES {
            return self.send_in_parts(asset, on_sent).await;
        }
        self.send_whole(asset, on_sent).await
    }

    /// Sends `asset` in parts (api/src/assets/uploads.rs): begun, each part of 50 MB sent in
    /// turn, then ended, adding it. A part failing drops the upload; one stopped midway (the
    /// window's cancel drops this future) R2 drops itself after 7 days.
    async fn send_in_parts(
        &self,
        asset: NewAsset,
        on_sent: Option<OnSent>,
    ) -> Result<Asset, NotUploaded> {
        let described = NewUpload {
            name: asset.name,
            mime: asset.mime,
            bytes: asset.bytes.size(),
            purpose: asset.purpose,
        };
        let started: StartedUpload = self
            .call(Method::POST, "/assets/uploads", Some(json_of(&described)?))
            .await?;
        let parts = match self.send_parts(&asset.bytes, &started, on_sent).await {
            Ok(parts) => parts,
            Err(failure) => {
                self.drop_upload(&started).await;
                return Err(failure);
            }
        };
        let end = UploadEnd {
            upload: started.upload,
            parts,
        };
        let path = format!("/assets/uploads/{}", segment(&started.asset));
        Ok(self.call(Method::POST, &path, Some(json_of(&end)?)).await?)
    }

    /// Sends each part of `bytes` to the upload `started`, in order, each read only as it goes;
    /// R2's tag for each. `on_sent` hears the whole file's bytes sent, never a part's alone.
    async fn send_parts(
        &self,
        bytes: &FileBytes,
        started: &StartedUpload,
        on_sent: Option<OnSent>,
    ) -> Result<Vec<SentPart>, NotUploaded> {
        // Shared by each part's reporter in turn, so the bar fills once across them all.
        let on_sent = on_sent.map(|on_sent| Arc::new(Mutex::new(on_sent)));
        let mut parts = Vec::new();
        for number in 1..=parts_of(bytes.size()) {
            let start = (number - 1) * PART_BYTES;
            let part = bytes
                .part(start, PART_BYTES)
                .await
                .map_err(|error| NotUploaded::Unreadable(error.to_string()))?;
            let path = self.path(&query(
                &format!("/assets/uploads/{}/{number}", segment(&started.asset)),
                &[("upload", Some(started.upload.clone()))],
            ));
            let file = FileUpload {
                method: Method::PUT,
                path: &path,
                mime: PART_MIME,
                bytes: part,
                on_sent: on_sent.as_ref().map(|on_sent| told_from(on_sent, start)),
            };
            parts.push(self.account.cloud().upload(&self.token, file).await?);
        }
        Ok(parts)
    }

    /// Drops the upload `started` and the parts it has. Its own failure goes unsaid: the upload
    /// failed already, and R2 drops one never ended after 7 days.
    async fn drop_upload(&self, started: &StartedUpload) {
        let path = self.path(&query(
            &format!("/assets/uploads/{}", segment(&started.asset)),
            &[("upload", Some(started.upload.clone()))],
        ));
        let _ = self
            .account
            .cloud()
            .empty(Method::DELETE, &path, &self.token, None)
            .await;
    }

    /// Sends `asset` whole, in one request: up to 100 MB.
    async fn send_whole(
        &self,
        asset: NewAsset,
        on_sent: Option<OnSent>,
    ) -> Result<Asset, NotUploaded> {
        let path = self.path(&query(
            "/assets",
            &[
                ("name", Some(asset.name)),
                ("purpose", Some(asset.purpose.as_str().to_string())),
                ("source", Some(asset.source.as_str().to_string())),
                ("sourceUrl", asset.source_url),
            ],
        ));
        let bytes = asset
            .bytes
            .whole()
            .await
            .map_err(|error| NotUploaded::Unreadable(error.to_string()))?;
        let file = FileUpload {
            method: Method::POST,
            path: &path,
            mime: &asset.mime,
            bytes,
            on_sent,
        };
        Ok(self.account.cloud().upload(&self.token, file).await?)
    }

    /// Changes what `change` gives of the org's asset `id`; `None` when it has none.
    pub async fn update_asset(
        &self,
        id: &str,
        change: &AssetChange,
    ) -> Result<Option<Asset>, Error> {
        let body =
            to_value(change).map_err(|error| Error(format!("an asset's change: {error}")))?;
        self.put_or_missing(&format!("/assets/{}", segment(id)), body)
            .await
    }

    /// Forgets the org's asset `id`, its bytes with it; false when it had none.
    pub async fn remove_asset(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/assets/{}", segment(id))).await
    }

    /// The bytes of the org's asset `id`: whole, or those `range` asks (`"bytes=0-1023"`).
    pub async fn asset_file(&self, id: &str, range: Option<&str>) -> Result<Fetched, Error> {
        let path = self.path(&format!("/assets/{}/file", segment(id)));
        let fetched = self.account.cloud().file(&path, &self.token, range).await;
        self.account.checked(fetched)
    }
}

/// `value` as a request's JSON body.
fn json_of(value: &impl Serialize) -> Result<serde_json::Value, NotUploaded> {
    to_value(value).map_err(|error| {
        NotUploaded::Refused(Refused::Unavailable(format!("an upload's body: {error}")))
    })
}

/// A reporter for one part, from byte `start` of the file on, telling `on_sent` the bytes sent
/// of the whole file: part 2 (from 50 MB) at 1 MB → 51 MB.
fn told_from(on_sent: &Arc<Mutex<OnSent>>, start: u64) -> OnSent {
    let on_sent = Arc::clone(on_sent);
    Box::new(move |sent| {
        let mut told = on_sent.lock().unwrap_or_else(PoisonError::into_inner);
        (*told)(start + sent);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::tests::Test;

    /// A file of `size` bytes, each its place's last eight bits.
    fn file(size: usize) -> Vec<u8> {
        (0..size).map(|at| (at % 256) as u8).collect()
    }

    fn new(name: &str, mime: &str, purpose: Purpose, size: usize) -> NewAsset {
        NewAsset {
            name: name.to_string(),
            mime: mime.to_string(),
            purpose,
            source: Source::Upload,
            source_url: None,
            bytes: FileBytes::Held(file(size)),
        }
    }

    /// `bytes` written to a new file in the system's temporary folder; its path.
    fn on_disk(bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("xsocial-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    // A part from the middle and the shorter last one, alike from memory and from disk.
    #[tokio::test]
    async fn reads_a_part_of_a_file_held_or_on_disk() {
        let held = FileBytes::Held(file(1000));
        let path = on_disk(&file(1000));
        let disk = FileBytes::Disk {
            path: path.clone(),
            size: 1000,
        };
        for bytes in [held, disk] {
            assert_eq!(bytes.part(100, 50).await.unwrap(), file(1000)[100..150]);
            assert_eq!(bytes.part(900, 500).await.unwrap(), file(1000)[900..]);
        }
        std::fs::remove_file(path).unwrap();
    }

    // A file of 100 MB and 1000 bytes on disk goes in three parts (50 MB, 50 MB, 1000 bytes),
    // the progress told rising across them to the whole file, and arrives byte for byte.
    #[tokio::test]
    async fn uploads_a_file_over_100_mb_in_parts_telling_the_whole_files_progress() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&told);
        let on_sent: OnSent = Box::new(move |sent| heard.lock().unwrap().push(sent));
        let size = MAX_REQUEST_BYTES as usize + 1000;
        let path = on_disk(&file(size));
        let asset = NewAsset {
            bytes: FileBytes::Disk {
                path: path.clone(),
                size: size as u64,
            },
            ..new("launch.mp4", "video/mp4", Purpose::Content, 0)
        };

        let video = as_jane.upload_asset(asset, on_sent).await.unwrap();
        std::fs::remove_file(path).unwrap();

        // A copy, so the lock isn't held while the file is read back.
        let told = told.lock().unwrap().clone();
        assert!(told.is_sorted(), "never back to the start of a part");
        assert!(told.contains(&PART_BYTES), "the first part ends at 50 MB");
        assert_eq!(told.last(), Some(&(size as u64)), "ends at the whole file");
        assert_eq!(video.bytes, size as i64);
        assert_eq!(video.name, "launch.mp4");
        let stored = as_jane.asset_file(&video.id, None).await.unwrap();
        assert!(stored.bytes == file(size), "the same bytes, in order");
    }

    // A 1 MB upload in 256 KB pieces reports each, and arrives byte for byte.
    #[tokio::test]
    async fn uploads_a_file_piece_by_piece_telling_how_much_has_gone() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();
        let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = std::sync::Arc::clone(&told);
        let on_sent: OnSent = Box::new(move |sent| heard.lock().unwrap().push(sent));

        let size = 1024 * 1024;
        let video = as_jane
            .upload_asset(
                new("launch.mp4", "video/mp4", Purpose::Content, size),
                on_sent,
            )
            .await
            .unwrap();

        assert_eq!(
            *told.lock().unwrap(),
            [262_144, 524_288, 786_432, 1_048_576],
            "told after each piece, ending at the whole file"
        );
        assert_eq!(video.bytes, size as i64);
        let stored = as_jane.asset_file(&video.id, None).await.unwrap();
        assert_eq!(stored.bytes, file(size), "the same bytes, in order");
    }

    // A link to a video streams it with no session, a part as a player seeks; an asset the org
    // doesn't have has none.
    #[tokio::test]
    async fn links_a_file_a_player_streams_without_a_session() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();
        let video = as_jane
            .add_asset(new("launch.mp4", "video/mp4", Purpose::Content, 4096))
            .await
            .unwrap();

        let link = as_jane.asset_link(&video.id).await.unwrap().unwrap();
        let part = reqwest::Client::new()
            .get(&link.url)
            .header(reqwest::header::RANGE, "bytes=256-511")
            .send()
            .await
            .unwrap();

        assert_eq!(part.status(), 206);
        assert_eq!(part.bytes().await.unwrap(), file(4096)[256..512]);
        assert_eq!(as_jane.asset_link("missing").await.unwrap(), None);
    }

    // A member adds the org's logo and a photo, its name in Arabic; the admin finds them by
    // purpose, reads a part of the photo as a video player would, marks it shipped with a note,
    // and removes the logo.
    #[tokio::test]
    async fn adds_reads_and_changes_the_orgs_assets() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();

        let logo = as_omar
            .add_asset(new("logo.svg", "image/svg+xml", Purpose::DesignSystem, 10))
            .await
            .unwrap();
        let photo = as_omar
            .add_asset(new("فريق العمل.png", "image/png", Purpose::Content, 1000))
            .await
            .unwrap();
        assert_eq!(photo.name, "فريق العمل.png");
        assert_eq!(photo.kind, Kind::Image);

        let brand = AssetFilter {
            purpose: Some(Purpose::DesignSystem),
            ..AssetFilter::default()
        };
        let page = as_jane.assets(&brand, None, 50).await.unwrap();
        assert_eq!(page.assets, std::slice::from_ref(&logo));

        let part = as_jane
            .asset_file(&photo.id, Some("bytes=10-19"))
            .await
            .unwrap();
        assert_eq!(part.status, 206);
        assert_eq!(part.bytes, file(1000)[10..20]);
        assert_eq!(part.content_range.as_deref(), Some("bytes 10-19/1000"));
        assert_eq!(part.mime.as_deref(), Some("image/png"));

        let change = AssetChange {
            shipped: Some(true),
            note: Some(Some("The team, for hiring posts".to_string())),
            ..AssetChange::default()
        };
        let shipped = as_jane
            .update_asset(&photo.id, &change)
            .await
            .unwrap()
            .unwrap();
        assert!(shipped.shipped_at.is_some());
        assert_eq!(shipped.note.as_deref(), Some("The team, for hiring posts"));

        assert!(as_jane.remove_asset(&logo.id).await.unwrap());
        assert_eq!(as_jane.asset(&logo.id).await.unwrap(), None);
        assert!(!as_jane.remove_asset(&logo.id).await.unwrap());
    }
}
