//! Assets (docs/content.md, §4.3): the org's library of images, videos and files, kept by the
//! API in R2, put in ideas (inline, as `![name](asset:<id>)`) and later attached to posts. The
//! shapes the API answers (api/src/assets.rs) and the desktop reads, the same on both sides.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ideas::ContentTag;
use crate::text_enum;

/// The most bytes an asset holds: 1024 MB (1 GB), past [`MAX_REQUEST_BYTES`], so a file that
/// big is sent in parts ([`PART_BYTES`]).
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// The most bytes one request to the API carries: 100 MB, what a Worker takes. A file up to it
/// may go in one `POST …/assets`; a bigger one goes in parts (`…/assets/uploads`).
pub const MAX_REQUEST_BYTES: u64 = 100 * 1024 * 1024;

/// The bytes of each part of a file sent in parts, but its last, which holds what is left: 50
/// MB, well under a request's limit. R2 wants every part but the last the same size, at least 5
/// MB. A 144 MB video → 50 + 50 + 44 MB.
pub const PART_BYTES: u64 = 50 * 1024 * 1024;

/// How many parts a file of `bytes` is sent in, each [`PART_BYTES`] but the last.
///
/// | bytes   | parts |
/// | ------- | ----- |
/// | 144 MB  | 3     |
/// | 50 MB   | 1     |
/// | 1024 MB | 21    |
/// | 0       | 0     |
pub fn parts_of(bytes: u64) -> u64 {
    bytes.div_ceil(PART_BYTES)
}

/// What an asset is, by its type ([`Kind::of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Video,
    /// Anything else: a PDF, a deck, a sheet, an archive.
    File,
}

text_enum!(Kind {
    Image => "image",
    Video => "video",
    File => "file",
});

impl Kind {
    /// The kind of a file of MIME type `mime`, by its top-level type, whatever its case.
    ///
    /// | mime                 | kind  |
    /// | -------------------- | ----- |
    /// | `image/png`          | image |
    /// | `Video/MP4`          | video |
    /// | `application/pdf`    | file  |
    pub fn of(mime: &str) -> Kind {
        let top = mime
            .split('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match top.as_str() {
            "image" => Kind::Image,
            "video" => Kind::Video,
            _ => Kind::File,
        }
    }
}

/// Where an asset came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A file of the user's: picked, dropped or pasted.
    Upload,
    /// A web address, fetched by the desktop.
    Url,
    /// A ref's picture.
    Ref,
    /// A lead's activity's picture.
    Activity,
}

text_enum!(Source {
    Upload => "upload",
    Url => "url",
    Ref => "ref",
    Activity => "activity",
});

/// What an asset is for: whose it is, and what may be done with it. Every asset has one, given
/// when it is added (never guessed), changed by hand. Apart from it, whether it has gone out in
/// one of the org's published posts ([`Asset::shipped_at`]).
///
/// | purpose         | whose          | e.g.                                        | in a post        |
/// | --------------- | -------------- | ------------------------------------------- | ---------------- |
/// | `content`       | the org's      | a team photo, a product video, a PDF guide  | yes: it is for that |
/// | `design-system` | the org's      | the logos, colours, fonts, templates        | to follow; as a part |
/// | `reference`     | someone else's | a competitor's post, a screenshot, a mood board | never        |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// The org's own, made to be posted: what it ships, or will.
    Content,
    /// The org's brand: what its posts follow to look like its own.
    DesignSystem,
    /// Someone else's, kept to learn from; never posted.
    Reference,
}

text_enum!(Purpose {
    Content => "content",
    DesignSystem => "design-system",
    Reference => "reference",
});

/// What holds an asset in the library, so it can't be deleted: deleting it would take it out of
/// what uses it (the database cascades), so it stays until that is gone. The first that holds:
///
/// | use       | it is                                      | to delete it                 |
/// | --------- | ------------------------------------------ | ---------------------------- |
/// | `shipped` | in a published post: the org's history     | never                        |
/// | `post`    | in a post drafted or scheduled on Publora  | take it out of the post      |
/// | `ref`     | a ref's file or picture                    | delete the ref               |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Shipped,
    Post,
    Ref,
}

text_enum!(Use {
    Shipped => "shipped",
    Post => "post",
    Ref => "ref",
});

impl Use {
    /// Why an asset so held can't be deleted, for the user: "It is in a post on Publora: take it
    /// out of the post first."
    pub fn why(self) -> &'static str {
        match self {
            Self::Shipped => "It went out in a published post, so it stays in the library.",
            Self::Post => "It is in a post on Publora: take it out of the post first.",
            Self::Ref => "It is a ref's file: delete the ref instead.",
        }
    }
}

/// An asset of the org's library. In JSON:
///
/// ```json
/// { "id": "…", "kind": "image", "name": "team.png", "mime": "image/png", "bytes": 48213,
///   "purpose": "content", "shippedAt": 1792000000000,
///   "note": "The 2026 offsite, for hiring posts", "alt": "The team at the offsite",
///   "source": "upload", "sourceUrl": null,
///   "tags": [{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }], "inUse": "shipped",
///   "createdBy": "<user>", "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub kind: Kind,
    /// Its file's name: "team.png".
    pub name: String,
    pub mime: String,
    /// How big it is.
    pub bytes: i64,
    pub purpose: Purpose,
    /// When it first went out in one of the org's published posts: landed in production. Set
    /// when Publora says a post with it is published, or by hand for one posted before; `None`
    /// while it hasn't (and always for a reference).
    pub shipped_at: Option<i64>,
    /// What it is and when to use it, for whoever picks it, people and the agent alike:
    /// "Primary logo, white, for dark backgrounds".
    pub note: Option<String>,
    /// What an image or a video shows, for those who can't see it; `None` until written.
    pub alt: Option<String>,
    pub source: Source,
    /// The address it was fetched from, when it came from one.
    pub source_url: Option<String>,
    /// Its content tags, by name.
    pub tags: Vec<ContentTag>,
    /// What holds it in the library, so it can't be deleted ([`Use`]); `None` for one that can.
    /// Missing from an API before 1.4.0, as `None`.
    #[serde(default)]
    pub in_use: Option<Use>,
    /// The member who added it.
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of assets, the latest added first, and the id of the next page's first; `None` after
/// the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AssetPage {
    pub assets: Vec<Asset>,
    pub next: Option<String>,
}

/// A link to an asset's file needing no session, for a player that can't send one (a `<video>`
/// streams by its `src` alone), as `GET /v1/orgs/<org>/assets/<id>/link` answers it:
/// `{ "path": "/v1/orgs/o-1/assets/a-1/file?expires=1767229200000&signature=9f…",
/// "expires": 1767229200000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileLink {
    /// Where the file is on the API, from its own address on.
    pub path: String,
    /// When the link stops opening the file, in milliseconds since the epoch.
    pub expires: i64,
}

/// A file of the user's to send in parts (`POST /v1/orgs/<org>/assets/uploads`): what the
/// library will say of it, checked before a byte is sent. In JSON: `{ "name": "demo.mp4",
/// "mime": "video/mp4", "bytes": 150994944, "purpose": "content" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewUpload {
    /// "demo.mp4".
    pub name: String,
    /// "video/mp4".
    pub mime: String,
    /// How big the whole file is, at most [`MAX_BYTES`].
    pub bytes: u64,
    pub purpose: Purpose,
}

/// An upload in parts begun, as the API answers it: `{ "asset": "0192f3a1…", "upload":
/// "AB12…" }`. Its parts go to `PUT …/assets/uploads/<asset>/<part>?upload=<upload>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartedUpload {
    /// The id the asset will have once the upload ends.
    pub asset: String,
    /// R2's id of the upload, which each part and its end name.
    pub upload: String,
}

/// A part sent, as the API answers it, which the upload's end lists: `{ "part": 2, "etag":
/// "6f1e…" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SentPart {
    /// Its place in the file, from 1.
    pub part: u16,
    /// R2's tag for its bytes.
    pub etag: String,
}

/// How an upload in parts ends (`POST …/assets/uploads/<asset>`): its id and every part sent,
/// in order. In JSON: `{ "upload": "AB12…", "parts": [{ "part": 1, "etag": "6f1e…" }] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UploadEnd {
    pub upload: String,
    pub parts: Vec<SentPart>,
}

/// What changes of an asset (`PUT /v1/orgs/<org>/assets/<id>`): each part given, in place of
/// what it had; `alt: null` or `note: null` takes it off. In JSON: `{ "name": "team.png" }`,
/// `{ "purpose": "design-system", "note": "Primary logo, for dark backgrounds" }`,
/// `{ "shipped": true }`, `{ "alt": "The team at the offsite", "tagIds": ["…"] }`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<Purpose>,
    /// True marks it shipped (gone out in one of the org's posts, before Xsocial knew of it);
    /// false takes that off. A reference never ships.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shipped: Option<bool>,
    /// Given (even as `null`), it replaces the note; left out, it stays.
    #[serde(
        default,
        deserialize_with = "crate::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub note: Option<Option<String>>,
    /// Given (even as `null`), it replaces the alt text; left out, it stays.
    #[serde(
        default,
        deserialize_with = "crate::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub alt: Option<Option<String>>,
    /// The org's content tags, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_ids: Option<Vec<String>>,
}

/// The MIME type of a file named `name`, by its extension, whatever its case: what a file picked
/// or dropped from disk is sent as. One this doesn't know is `application/octet-stream`, a file.
///
/// | name               | type                         |
/// | ------------------ | ---------------------------- |
/// | `team.PNG`         | `image/png`                  |
/// | `demo.mov`         | `video/quicktime`            |
/// | `deck.pdf`         | `application/pdf`            |
/// | `notes`, `a.xyz`   | `application/octet-stream`   |
pub fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "key" => "application/vnd.apple.keynote",
        "csv" => "text/csv",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// The id of the asset an idea's markdown embeds, from its `asset:<id>` address; `None` for any
/// other address.
///
/// | src                         | id      |
/// | --------------------------- | ------- |
/// | `asset:0192f3a1`            | 0192f3a1 |
/// | `https://acme.com/team.png` | `None`  |
/// | `asset:`                    | `None`  |
pub fn embedded(src: &str) -> Option<&str> {
    src.strip_prefix("asset:").filter(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_an_assets_kind_by_its_type() {
        assert_eq!(Kind::of("image/png"), Kind::Image);
        assert_eq!(Kind::of("Video/MP4"), Kind::Video);
        assert_eq!(Kind::of("application/pdf"), Kind::File);
        assert_eq!(Kind::of(""), Kind::File);
    }

    #[test]
    fn knows_a_files_type_by_its_extension() {
        assert_eq!(mime_of("team.PNG"), "image/png");
        assert_eq!(mime_of("demo.mov"), "video/quicktime");
        assert_eq!(mime_of("deck.pdf"), "application/pdf");
        assert_eq!(mime_of("notes"), "application/octet-stream");
        assert_eq!(mime_of("a.xyz"), "application/octet-stream");
        assert_eq!(Kind::of(mime_of("clip.webm")), Kind::Video);
    }

    #[test]
    fn counts_the_parts_a_file_is_sent_in() {
        let megabytes = |count: u64| count * 1024 * 1024;
        assert_eq!(parts_of(megabytes(144)), 3);
        assert_eq!(parts_of(megabytes(50)), 1);
        assert_eq!(parts_of(megabytes(50) + 1), 2);
        assert_eq!(parts_of(MAX_BYTES), 21);
        assert_eq!(parts_of(0), 0);
    }

    #[test]
    fn finds_the_asset_an_idea_embeds() {
        assert_eq!(embedded("asset:0192f3a1"), Some("0192f3a1"));
        assert_eq!(embedded("https://acme.com/team.png"), None);
        assert_eq!(embedded("asset:"), None);
    }

    #[test]
    fn tells_an_alt_left_out_from_one_taken_off() {
        let left: AssetChange = serde_json::from_str(r#"{ "name": "a.png" }"#).unwrap();
        let taken: AssetChange = serde_json::from_str(r#"{ "alt": null }"#).unwrap();
        assert_eq!(left.alt, None);
        assert_eq!(taken.alt, Some(None));
    }
}
