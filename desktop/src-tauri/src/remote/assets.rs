//! The org's library of images, videos and files on the API (api/src/assets.rs): the org's, so
//! any member reads and changes any of it. Each asset says what it is for (its `purpose`) and
//! when it first shipped. The answers are packages/core's (`assets`), as the API writes them;
//! what the app asks with is here ([`AssetFilter`], [`NewAsset`]), the shapes the window's
//! commands and the MCP tools take too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::to_value;
use xsocial_core::assets::{Asset, AssetChange, AssetPage, FileLink, Kind, Purpose, Source};

use crate::cloud::{Fetched, FileUpload, OnSent, Refused, segment};
use crate::remote::{Remote, query};
use crate::state::Error;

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

/// A file to add to the library: its name, its type, what it is for, where it came from.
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
    pub bytes: Vec<u8>,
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
        let added = self.send_asset(asset, None).await;
        self.account.checked(added)
    }

    /// [`Remote::add_asset`] reporting progress, keeping the API's refusal for the window to word.
    pub async fn upload_asset(&self, asset: NewAsset, on_sent: OnSent) -> Result<Asset, Refused> {
        let added = self.send_asset(asset, Some(on_sent)).await;
        self.checked(added)
    }

    async fn send_asset(&self, asset: NewAsset, on_sent: Option<OnSent>) -> Result<Asset, Refused> {
        let path = self.path(&query(
            "/assets",
            &[
                ("name", Some(asset.name)),
                ("purpose", Some(asset.purpose.as_str().to_string())),
                ("source", Some(asset.source.as_str().to_string())),
                ("sourceUrl", asset.source_url),
            ],
        ));
        let file = FileUpload {
            method: reqwest::Method::POST,
            path: &path,
            mime: &asset.mime,
            bytes: asset.bytes,
            on_sent,
        };
        self.account.cloud().upload(&self.token, file).await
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
            bytes: file(size),
        }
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
