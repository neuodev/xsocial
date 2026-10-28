//! Publications (docs/content.md, §4.5): the org's posts in Publora, each a Publora post group
//! (its text, the channels it goes out on, its media and time), and what we know of it that
//! Publora has no place for (its idea, refs and tags). The shapes the API answers and the desktop
//! reads ([`Publication`], [`Listed`]), what drafting and changing one take ([`NewPublication`],
//! [`PublicationChange`]), and each platform's limits ([`limits`], [`problems`]), the same on
//! both sides: the composer shows what breaks them as it is written, and the API refuses to
//! schedule past them (stage 7).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::channels::Platform;
use crate::ideas::ContentTag;
use crate::text_enum;

/// Where a publication, or its post on one channel, stands, as Publora says it, in our
/// kebab-case (Publora's `partially_published` is `partially-published`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Being written: no time yet, nothing sent.
    Draft,
    /// Waiting for its time.
    Scheduled,
    /// Its time has come, and it is about to go out.
    Pending,
    /// Going out now.
    Processing,
    /// Out, on every channel.
    Published,
    /// Out on some channels, failed on others.
    PartiallyPublished,
    /// Failed on every channel; each post says why.
    Failed,
}

text_enum!(Status {
    Draft => "draft",
    Scheduled => "scheduled",
    Pending => "pending",
    Processing => "processing",
    Published => "published",
    PartiallyPublished => "partially-published",
    Failed => "failed",
});

impl Status {
    /// The status Publora names `text`: its own words, `partially_published` with an
    /// underscore; `None` for a word it has added since.
    ///
    /// | Publora's             | ours                  |
    /// | --------------------- | --------------------- |
    /// | `draft`               | `draft`               |
    /// | `partially_published` | `partially-published` |
    /// | `archived`            | none                  |
    pub fn of_publora(text: &str) -> Option<Status> {
        let ours = text.replace('_', "-");
        STATUSES.into_iter().find(|status| status.as_str() == ours)
    }

    /// Whether a publication standing so can still be written: a draft, or one waiting for its
    /// time (which writing re-checks). One going out, out or failed is as it is.
    pub fn editable(self) -> bool {
        matches!(self, Status::Draft | Status::Scheduled)
    }
}

/// Every status, in the order `text_enum!` names them.
pub const STATUSES: [Status; 7] = [
    Status::Draft,
    Status::Scheduled,
    Status::Pending,
    Status::Processing,
    Status::Published,
    Status::PartiallyPublished,
    Status::Failed,
];

/// What a medium attached to a publication is, as Publora sorts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediumKind {
    Image,
    Video,
    /// A PDF, which LinkedIn shows as a carousel.
    Document,
}

text_enum!(MediumKind {
    Image => "image",
    Video => "video",
    Document => "document",
});

impl MediumKind {
    /// The kind of a file of type `mime`; `None` for one Publora takes no file of (it takes
    /// images, videos and PDFs only).
    ///
    /// | mime              | kind     |
    /// | ----------------- | -------- |
    /// | `image/png`       | image    |
    /// | `video/mp4`       | video    |
    /// | `application/pdf` | document |
    /// | `text/plain`      | none     |
    pub fn of(mime: &str) -> Option<MediumKind> {
        let mime = mime.to_ascii_lowercase();
        if mime.starts_with("image/") {
            return Some(MediumKind::Image);
        }
        if mime.starts_with("video/") {
            return Some(MediumKind::Video);
        }
        (mime == "application/pdf").then_some(MediumKind::Document)
    }
}

/// A file attached to a publication, as Publora keeps it, and which file of the library it is
/// (`assetId`; `None` for one attached in Publora's app). In JSON:
///
/// ```json
/// { "id": "65f8a1b2c3d4e5f6a7b8c9d0", "assetId": "…", "name": "team.png", "kind": "image",
///   "mime": "image/png", "ready": true }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Medium {
    /// Publora's id for it, to take it off with.
    pub id: String,
    pub asset_id: Option<String>,
    pub name: Option<String>,
    pub kind: Option<MediumKind>,
    pub mime: Option<String>,
    /// Whether Publora has it whole and checked; false while it is still being taken in, or
    /// when it failed.
    pub ready: bool,
}

/// A publication's post on one channel, once Publora made it: where it stands there, its id on
/// the platform once out, and why it failed, when it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChannelPost {
    /// The channel, as the org's channels name it: "linkedin-Tz9W5i6ZYG".
    pub platform_id: String,
    pub status: Status,
    /// Its id on the platform, once out: "urn:li:share:7…"; `None` before.
    pub posted_id: Option<String>,
    /// Why it failed, in Publora's words; `None` unless it did.
    pub error: Option<String>,
}

/// A publication, whole, as the API answers it: Publora's post group, and what we know of it.
/// In JSON:
///
/// ```json
/// { "id": "507f1f77bcf86cd799439011", "status": "draft", "content": "Hiring is a team sport…",
///   "channels": ["linkedin-Tz9W5i6ZYG", "twitter-123"], "scheduledAt": null,
///   "firstComment": "The full guide: https://…", "media": [{ … }], "posts": [{ … }],
///   "ideaId": "…", "refIds": ["…"], "tags": [{ … }], "createdBy": "<user>" }
/// ```
///
/// One made in Publora's app has no idea, refs, tags or maker of ours: `createdBy` is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Publication {
    /// Publora's post group id.
    pub id: String,
    pub status: Status,
    /// Its text, one for every channel.
    pub content: String,
    /// The channels it goes out on, as the org's channels name them.
    pub channels: Vec<String>,
    /// When it goes (or went) out, in milliseconds; `None` for a draft.
    pub scheduled_at: Option<i64>,
    /// The first comment posted under it, where the platform takes one (LinkedIn's "link in the
    /// first comment"); `None` for none.
    pub first_comment: Option<String>,
    pub media: Vec<Medium>,
    /// Its post on each channel, once Publora made them.
    pub posts: Vec<ChannelPost>,
    /// The idea it was drafted from; `None` for none.
    pub idea_id: Option<String>,
    /// The refs it learned from.
    pub ref_ids: Vec<String>,
    pub tags: Vec<ContentTag>,
    /// The member who drafted it; `None` for one made in Publora's app.
    pub created_by: Option<String>,
}

/// A publication as a list shows it: what Publora lists of it, and what we know of it. In JSON:
///
/// ```json
/// { "id": "…", "status": "draft", "content": "Hiring is a team sport…",
///   "channels": ["linkedin-Tz9W5i6ZYG"], "scheduledAt": null, "media": 2,
///   "createdAt": 1792000000000, "updatedAt": 1792000000000, "ideaId": null, "tags": [] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    pub status: Status,
    pub content: String,
    pub channels: Vec<String>,
    pub scheduled_at: Option<i64>,
    /// How many files it carries.
    pub media: usize,
    pub created_at: i64,
    pub updated_at: i64,
    pub idea_id: Option<String>,
    pub tags: Vec<ContentTag>,
}

/// A page of publications, the latest made first, and where the next page starts (`None` after
/// the last).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PublicationPage {
    pub publications: Vec<Listed>,
    pub next: Option<String>,
}

/// A draft to make (`POST /v1/orgs/<org>/publications`): its text and channels, a first comment
/// if any, what it comes from, and the library's files to attach. In JSON:
///
/// ```json
/// { "content": "Hiring is a team sport…", "channels": ["linkedin-Tz9W5i6ZYG"],
///   "firstComment": null, "ideaId": "…", "refIds": [], "tagIds": [], "assetIds": ["…"] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPublication {
    pub content: String,
    pub channels: Vec<String>,
    #[serde(default)]
    pub first_comment: Option<String>,
    #[serde(default)]
    pub idea_id: Option<String>,
    #[serde(default)]
    pub ref_ids: Vec<String>,
    #[serde(default)]
    pub tag_ids: Vec<String>,
    #[serde(default)]
    pub asset_ids: Vec<String>,
}

/// What to change of a publication (`PUT /v1/orgs/<org>/publications/<id>`): each part given
/// replaces what it had, one left out keeps it; an empty first comment takes it off. In JSON:
///
/// ```json
/// { "content": "Hiring is a team sport, and…", "channels": ["linkedin-Tz9W5i6ZYG"],
///   "firstComment": "", "refIds": ["…"], "tagIds": [] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationChange {
    /// Its text and its first comment are written whole by the window only: left out of the
    /// schema MCP clients read, as an agent changes them by its edits (the desktop's
    /// `edit_publication`), never by sending them all again.
    #[serde(default)]
    #[schemars(skip)]
    pub content: Option<String>,
    #[serde(default)]
    pub channels: Option<Vec<String>>,
    #[serde(default)]
    #[schemars(skip)]
    pub first_comment: Option<String>,
    #[serde(default)]
    pub ref_ids: Option<Vec<String>>,
    #[serde(default)]
    pub tag_ids: Option<Vec<String>>,
}

/// When to send a publication (`POST /v1/orgs/<org>/publications/<id>/schedule`): a moment, in
/// milliseconds since 1970, UTC. In JSON: `{ "at": 1772373600000 }` (1 March 2026, 14:00 UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    pub at: i64,
}

/// The moments a list of publications keeps to, both ends in, in milliseconds since 1970, UTC:
/// a calendar's weeks. In JSON: `{ "after": 1772323200000, "before": 1772928000000 }` (1 to 8
/// March 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    pub after: i64,
    pub before: i64,
}

/// How far ahead a publication must be scheduled at the least: a minute, so Publora never takes
/// its time for one already past (it clamps such a time to its own clock).
pub const SOONEST_MS: i64 = 60_000;

/// How far ahead a publication can be scheduled at most: a year.
pub const LATEST_MS: i64 = 365 * 24 * 60 * 60 * 1000;

/// Why a publication can't be scheduled `at`, when it is `now`: a time past, or too soon to send
/// at, or over a year ahead; `None` for one it can be.
///
/// | at, from now  | problem                                   |
/// | ------------- | ----------------------------------------- |
/// | −5 minutes    | "That time has passed: pick one ahead"    |
/// | +30 seconds   | "Pick a time at least a minute ahead"     |
/// | +2 days       | none                                      |
/// | +400 days     | "Pick a time within a year"               |
pub fn when_problem(at: i64, now: i64) -> Option<&'static str> {
    if at <= now {
        return Some("That time has passed: pick one ahead");
    }
    if at < now + SOONEST_MS {
        return Some("Pick a time at least a minute ahead");
    }
    (at > now + LATEST_MS).then_some("Pick a time within a year")
}

/// Why `publication` can't go out as it is: the limits it breaks on its channels' platforms,
/// all of them, in words (core's [`problems`]); `None` when it fits them all. A channel on a
/// platform we don't publish to is left out, and its media are counted by the kind Publora gave.
///
/// | publication                      | unsendable                                              |
/// | -------------------------------- | ------------------------------------------------------- |
/// | 312 characters on LinkedIn and X | "It can't go out yet: X takes 280 characters; this is 312" |
/// | "Hi" on Instagram, no file       | "It can't go out yet: Instagram needs an image or a video" |
/// | "Hi" on LinkedIn                 | none                                                    |
pub fn unsendable(publication: &Publication) -> Option<String> {
    let platforms: Vec<Platform> = publication
        .channels
        .iter()
        .filter_map(|channel| Platform::of(channel))
        .collect();
    let media: Vec<MediumKind> = publication
        .media
        .iter()
        .filter_map(|medium| medium.kind)
        .collect();
    let found = problems(&publication.content, &platforms, &media);
    if found.is_empty() {
        return None;
    }
    let says: Vec<String> = found.into_iter().map(|problem| problem.says).collect();
    Some(format!("It can't go out yet: {}", says.join("; ")))
}

/// What a platform takes in one post: its most characters, and its most images, videos and
/// documents, one kind at a time; and whether it takes a post without media at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub characters: usize,
    pub images: usize,
    pub videos: usize,
    pub documents: usize,
    /// Whether it needs a file to post (Instagram, TikTok, YouTube, Pinterest).
    pub media_required: bool,
}

/// What `platform` takes in one post (docs/content.md, §4.4; Publora's platform limits). X counts
/// 280 characters a post on a standard account.
///
/// | platform  | characters | images | videos | documents | media required |
/// | --------- | ---------- | ------ | ------ | --------- | -------------- |
/// | LinkedIn  | 3,000      | 20     | 1      | 1         | no             |
/// | X         | 280        | 4      | 1      | 0         | no             |
/// | Threads   | 500        | 10     | 1      | 0         | no             |
/// | Bluesky   | 300        | 4      | 1      | 0         | no             |
/// | Mastodon  | 500        | 4      | 1      | 0         | no             |
/// | Instagram | 2,200      | 10     | 1      | 0         | yes            |
/// | Facebook  | 63,206     | 10     | 1      | 0         | no             |
/// | TikTok    | 2,200      | 35     | 1      | 0         | yes            |
/// | YouTube   | 5,000      | 0      | 1      | 0         | yes            |
/// | Pinterest | 500        | 1      | 1      | 0         | yes            |
/// | Telegram  | 4,096      | 10     | 1      | 1         | no             |
pub fn limits(platform: Platform) -> Limits {
    let (characters, images, videos, documents, media_required) = match platform {
        Platform::Linkedin => (3_000, 20, 1, 1, false),
        Platform::Twitter => (280, 4, 1, 0, false),
        Platform::Threads => (500, 10, 1, 0, false),
        Platform::Bluesky => (300, 4, 1, 0, false),
        Platform::Mastodon => (500, 4, 1, 0, false),
        Platform::Instagram => (2_200, 10, 1, 0, true),
        Platform::Facebook => (63_206, 10, 1, 0, false),
        Platform::Tiktok => (2_200, 35, 1, 0, true),
        Platform::Youtube => (5_000, 0, 1, 0, true),
        Platform::Pinterest => (500, 1, 1, 0, true),
        Platform::Telegram => (4_096, 10, 1, 1, false),
    };
    Limits {
        characters,
        images,
        videos,
        documents,
        media_required,
    }
}

/// A limit a publication breaks on one of its platforms, in words for the user. In JSON:
/// `{ "platform": "twitter", "says": "X takes 280 characters; this is 312" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub platform: Platform,
    pub says: String,
}

/// The limits `content` with `media` breaks on each of `platforms`, platform by platform in
/// their order, each platform once; none when it fits them all. Characters are counted as the
/// user sees them (an emoji is one).
///
/// | content              | media          | platforms   | problems                                   |
/// | -------------------- | -------------- | ----------- | ------------------------------------------ |
/// | 312 characters       | none           | LinkedIn, X | X: "X takes 280 characters; this is 312"   |
/// | "Hi"                 | 5 images       | X           | X: "X takes 4 images; this has 5"          |
/// | "Hi"                 | image, video   | LinkedIn    | LinkedIn: "LinkedIn takes images, a video or a document, one kind at a time" |
/// | "Hi"                 | none           | Instagram   | Instagram: "Instagram needs an image or a video" |
/// | "Hi"                 | a PDF          | X           | X: "X takes no documents"                  |
/// | "   "                | none           | LinkedIn    | LinkedIn: "Write something to post"        |
pub fn problems(content: &str, platforms: &[Platform], media: &[MediumKind]) -> Vec<Problem> {
    let characters = content.chars().count();
    let count = |kind: MediumKind| media.iter().filter(|each| **each == kind).count();
    let (images, videos, documents) = (
        count(MediumKind::Image),
        count(MediumKind::Video),
        count(MediumKind::Document),
    );
    // How many kinds of media it mixes: an image and a video are two.
    let kinds = [images, videos, documents]
        .iter()
        .filter(|count| **count > 0)
        .count();

    let mut seen: Vec<Platform> = Vec::new();
    let mut found = Vec::new();
    for platform in platforms.iter().copied() {
        if seen.contains(&platform) {
            continue;
        }
        seen.push(platform);
        let limit = limits(platform);
        let name = name_of(platform);
        let mut say = |says: String| found.push(Problem { platform, says });

        // Its text: some, and no more than the platform takes.
        if content.trim().is_empty() {
            say("Write something to post".to_string());
        } else if characters > limit.characters {
            say(format!(
                "{name} takes {} characters; this is {characters}",
                thousands(limit.characters)
            ));
        }

        // Its media: one kind at a time, as many as the platform takes of it, and some where it
        // needs them.
        if kinds > 1 {
            say(format!(
                "{name} takes images, a video or a document, one kind at a time"
            ));
        }
        for (kind, has, takes) in [
            ("images", images, limit.images),
            ("videos", videos, limit.videos),
            ("documents", documents, limit.documents),
        ] {
            if has > 0 && takes == 0 {
                say(format!("{name} takes no {kind}"));
            } else if has > takes {
                say(format!("{name} takes {takes} {kind}; this has {has}"));
            }
        }
        if limit.media_required && media.is_empty() {
            say(format!("{name} needs an image or a video"));
        }
    }
    found
}

/// How much more text one platform takes: its most characters, and how many are left of them
/// (below zero when past it). In JSON: `{ "platform": "twitter", "takes": 280, "left": -32 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub platform: Platform,
    pub takes: usize,
    pub left: i64,
}

/// How much more text `content` has room for on each of `platforms`, each platform once, in
/// their order: the composer's counts, beside each channel. Characters are counted as
/// [`problems`] counts them (an emoji is one).
///
/// | content        | platforms   | room                                           |
/// | -------------- | ----------- | ---------------------------------------------- |
/// | 312 characters | LinkedIn, X | LinkedIn 3,000 − 312 = 2,688; X 280 − 312 = −32 |
/// | ""             | X, X        | X 280                                          |
pub fn room(content: &str, platforms: &[Platform]) -> Vec<Room> {
    let characters = content.chars().count() as i64;
    let mut found: Vec<Room> = Vec::new();
    for platform in platforms.iter().copied() {
        // A platform twice (two LinkedIn channels) is said once.
        if found.iter().any(|each| each.platform == platform) {
            continue;
        }
        let takes = limits(platform).characters;
        found.push(Room {
            platform,
            takes,
            left: takes as i64 - characters,
        });
    }
    found
}

/// A platform's name as the user knows it: "X" for `twitter`.
pub fn name_of(platform: Platform) -> &'static str {
    match platform {
        Platform::Linkedin => "LinkedIn",
        Platform::Twitter => "X",
        Platform::Threads => "Threads",
        Platform::Bluesky => "Bluesky",
        Platform::Mastodon => "Mastodon",
        Platform::Instagram => "Instagram",
        Platform::Facebook => "Facebook",
        Platform::Tiktok => "TikTok",
        Platform::Youtube => "YouTube",
        Platform::Pinterest => "Pinterest",
        Platform::Telegram => "Telegram",
    }
}

/// A count with a comma every three digits: 3000 → "3,000"; 280 → "280".
fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        // A comma before each group of three counted from the right: "63206" → "63,206".
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Why Publora refused a request about a publication, answering `code` with `body` (its JSON
/// `{ "error": …, "code": … }` when it says one), in words saying what to do.
///
/// | code | body's code                 | says                                                        |
/// | ---- | --------------------------- | ----------------------------------------------------------- |
/// | 401  | any                         | Publora rejected the API key (401): check it in Settings    |
/// | 404  | any                         | Publora has no such publication (404)                       |
/// | 400  | `POST_NOT_EDITABLE`         | it went out, or failed: it can't be changed now             |
/// | 409  | `POST_PUBLISH_IN_PROGRESS`  | it is going out now: try again in a moment                  |
/// | 400  | `PLATFORM_AUTH_EXPIRED`     | a channel must be reconnected on app.publora.com            |
/// | 400  | `MEDIA_REQUIRED`            | a channel needs an image or a video                         |
/// | 400  | `SCHEDULED_TIME_IN_PAST`    | the time passed by Publora's clock: pick one ahead          |
/// | 400  | `PLATFORMS_REQUIRED`        | choose a channel to post on                                 |
/// | 403  | any, "error": "Limit…"      | "Publora's plan doesn't allow it: Limit…"                   |
/// | 400  | other, "error": "Too long"  | "Publora refused (400): Too long"                           |
pub fn refusal(code: u16, body: &str) -> String {
    let said: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let word = said["code"].as_str().unwrap_or_default();
    let message = said["error"]
        .as_str()
        .or(said["message"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| body.chars().take(200).collect());
    match (code, word) {
        (401, _) => "Publora rejected the API key (401): check it in Settings".to_string(),
        (404, _) => "Publora has no such publication (404)".to_string(),
        (_, "POST_NOT_EDITABLE") => {
            "this publication went out, or failed: it can't be changed now".to_string()
        }
        (_, "POST_PUBLISH_IN_PROGRESS") => {
            "this publication is going out now: try again in a moment".to_string()
        }
        (_, "PLATFORM_AUTH_EXPIRED") => {
            "a channel must be reconnected on app.publora.com before it can post".to_string()
        }
        (_, "MEDIA_REQUIRED") => "a channel needs an image or a video to post".to_string(),
        (_, "SCHEDULED_TIME_IN_PAST") => {
            "that time has passed by Publora's clock: pick one ahead".to_string()
        }
        (_, "PLATFORMS_REQUIRED") => "choose a channel to post on".to_string(),
        // Its plan's limits: the platforms it allows, how many posts a day, how far ahead.
        (403, _) => format!("Publora's plan doesn't allow it: {message}"),
        (code, _) => format!("Publora refused ({code}): {message}"),
    }
}

// --- Publora's words ------------------------------------------------------------------------
//
// What Publora answers about posts (docs.publora.com: get-post, list-posts, create-post,
// get-upload-url), read loosely (a field it adds is ignored), and made ours with what D1 knows
// of each ([`Ours`]).

/// `GET /get-post/:postGroupId`'s answer: the group, its post on each channel, and its media.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostGroup {
    pub post_group_id: String,
    pub status: String,
    /// Its text, where Publora says it for the group; else each post's.
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub scheduled_time: Option<String>,
    /// The channels, as "linkedin-Tz9W5i6ZYG".
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub first_comments: Vec<PostComment>,
    #[serde(default)]
    pub posts: Vec<PlatformPost>,
    #[serde(default)]
    pub media: Vec<PostMedium>,
}

/// A first comment, as Publora keeps it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PostComment {
    pub text: String,
}

/// A group's post on one channel: its platform ("linkedin") and raw id ("Tz9W5i6ZYG").
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPost {
    pub platform: String,
    pub platform_id: String,
    #[serde(default)]
    pub content: Option<String>,
    pub status: String,
    #[serde(default)]
    pub posted_id: Option<String>,
    #[serde(default)]
    pub error: Option<PostError>,
}

/// Why a post failed, in Publora's words.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PostError {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
}

/// A file attached to a group, as Publora keeps it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostMedium {
    pub media_id: String,
    #[serde(default)]
    pub source_file_name: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    pub status: String,
}

/// What D1 knows of a publication (`publication_sources` and its links): its idea, refs and
/// tags, who drafted it, and which file of the library each of its media is, by Publora's
/// media id. All empty for one made in Publora's app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ours {
    pub idea_id: Option<String>,
    pub ref_ids: Vec<String>,
    pub tags: Vec<ContentTag>,
    pub created_by: Option<String>,
    /// (Publora's media id, the library's asset id).
    pub assets: Vec<(String, String)>,
}

impl PostGroup {
    /// The group as ours, with what D1 knows of it; `None` for a status Publora has added since,
    /// which we can't say anything of.
    pub fn publication(self, ours: Ours) -> Option<Publication> {
        let status = Status::of_publora(&self.status)?;
        // Its text: the group's, else its first post's ("" for a draft with no channel yet).
        let content = self
            .content
            .or_else(|| self.posts.iter().find_map(|post| post.content.clone()))
            .unwrap_or_default();
        let media = self
            .media
            .into_iter()
            .map(|medium| Medium {
                asset_id: ours
                    .assets
                    .iter()
                    .find(|(media_id, _)| *media_id == medium.media_id)
                    .map(|(_, asset_id)| asset_id.clone()),
                ready: medium.status == "ready",
                kind: medium.kind.as_deref().and_then(medium_kind),
                id: medium.media_id,
                name: medium.source_file_name,
                mime: medium.mime_type,
            })
            .collect();
        let posts = self
            .posts
            .into_iter()
            .filter_map(|post| {
                Some(ChannelPost {
                    platform_id: format!("{}-{}", post.platform, post.platform_id),
                    status: Status::of_publora(&post.status)?,
                    posted_id: post.posted_id,
                    error: post.error.and_then(|error| error.message.or(error.code)),
                })
            })
            .collect();
        Some(Publication {
            id: self.post_group_id,
            status,
            content,
            channels: self.platforms,
            scheduled_at: self.scheduled_time.as_deref().and_then(ms_of),
            first_comment: self
                .first_comments
                .into_iter()
                .next()
                .map(|first| first.text),
            media,
            posts,
            idea_id: ours.idea_id,
            ref_ids: ours.ref_ids,
            tags: ours.tags,
            created_by: ours.created_by,
        })
    }
}

/// A medium's kind as Publora names it ("image", "video", "document").
fn medium_kind(kind: &str) -> Option<MediumKind> {
    [MediumKind::Image, MediumKind::Video, MediumKind::Document]
        .into_iter()
        .find(|each| each.as_str() == kind)
}

/// `GET /list-posts`'s answer: a page of groups, and whether another follows.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ListedPosts {
    #[serde(default)]
    pub posts: Vec<ListedPost>,
    pub pagination: Pagination,
}

/// Where a page of Publora's lists stands.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub page: u32,
    pub has_next_page: bool,
}

/// One group as Publora lists it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPost {
    pub post_group_id: String,
    #[serde(default)]
    pub content: String,
    pub status: String,
    #[serde(default)]
    pub scheduled_time: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub platforms: Vec<ListedPlatform>,
    #[serde(default)]
    pub media_urls: Vec<String>,
}

/// A channel of a listed group, as "linkedin-Tz9W5i6ZYG".
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPlatform {
    pub platform_id: String,
}

impl ListedPost {
    /// The group as a list shows it, with its idea and tags from D1; `None` for a status Publora
    /// has added since, or a time it wrote that can't be read.
    pub fn listed(self, idea_id: Option<String>, tags: Vec<ContentTag>) -> Option<Listed> {
        Some(Listed {
            status: Status::of_publora(&self.status)?,
            created_at: ms_of(&self.created_at)?,
            updated_at: ms_of(&self.updated_at)?,
            scheduled_at: self.scheduled_time.as_deref().and_then(ms_of),
            channels: self
                .platforms
                .into_iter()
                .map(|platform| platform.platform_id)
                .collect(),
            media: self.media_urls.len(),
            id: self.post_group_id,
            content: self.content,
            idea_id,
            tags,
        })
    }
}

/// `POST /create-post`'s answer: the new group's id.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedPost {
    pub post_group_id: String,
}

/// `POST /get-upload-url`'s answer: where to put a file's bytes, and its id in the group.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadUrl {
    pub upload_url: String,
    pub media_id: String,
}

/// A moment Publora writes ("2026-03-01T14:00:00.000Z"), in milliseconds; `None` for one that
/// can't be read.
///
/// | written                        | ms              |
/// | ------------------------------ | --------------- |
/// | `2026-03-01T14:00:00.000Z`     | 1772373600000   |
/// | `2026-03-01T15:00:00+01:00`    | 1772373600000   |
/// | `tomorrow`                     | none            |
pub fn ms_of(written: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(written)
        .ok()
        .map(|moment| moment.timestamp_millis())
}

/// A moment in milliseconds as Publora takes it: ISO 8601 in UTC, to the millisecond;
/// 1772373600000 → "2026-03-01T14:00:00.000Z". `None` for one out of range.
pub fn iso_of(ms: i64) -> Option<String> {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|moment| moment.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_group_as_ours_with_what_d1_knows() {
        let group: PostGroup = serde_json::from_value(serde_json::json!({
            "success": true,
            "postGroupId": "g1",
            "status": "partially_published",
            "scheduledTime": "2026-03-01T14:00:00.000Z",
            "platforms": ["linkedin-A", "twitter-B"],
            "firstComments": [{ "text": "The guide: https://acme.com" }],
            "posts": [
                { "platform": "linkedin", "platformId": "A", "content": "Hiring…",
                  "status": "published", "postedId": "urn:li:share:1", "isThread": false },
                { "platform": "twitter", "platformId": "B", "content": "Hiring…",
                  "status": "failed", "postedId": null,
                  "error": { "code": "RATE_LIMITED", "message": "Rate limited" } }
            ],
            "media": [{ "mediaId": "m1", "sourceFileName": "team.png", "type": "image",
                        "mimeType": "image/png", "status": "ready", "url": null }]
        }))
        .unwrap();
        let ours = Ours {
            idea_id: Some("i".to_string()),
            assets: vec![("m1".to_string(), "a1".to_string())],
            ..Ours::default()
        };

        let publication = group.publication(ours).unwrap();

        assert_eq!(publication.status, Status::PartiallyPublished);
        assert_eq!(publication.content, "Hiring…");
        assert_eq!(publication.scheduled_at, Some(1_772_373_600_000));
        assert_eq!(
            publication.first_comment.as_deref(),
            Some("The guide: https://acme.com")
        );
        assert_eq!(publication.media[0].asset_id.as_deref(), Some("a1"));
        assert_eq!(publication.media[0].kind, Some(MediumKind::Image));
        assert!(publication.media[0].ready);
        assert_eq!(publication.posts[1].platform_id, "twitter-B");
        assert_eq!(publication.posts[1].error.as_deref(), Some("Rate limited"));
        assert_eq!(publication.idea_id.as_deref(), Some("i"));
    }

    #[test]
    fn reads_a_listed_group_and_its_times() {
        let posts: ListedPosts = serde_json::from_value(serde_json::json!({
            "success": true,
            "posts": [{ "postGroupId": "g1", "content": "Hi", "status": "draft",
                        "scheduledTime": null, "createdAt": "2026-03-01T14:00:00.000Z",
                        "updatedAt": "2026-03-01T14:00:00.000Z",
                        "platforms": [{ "platformId": "linkedin-A", "platform": "linkedin",
                                        "status": "draft" }],
                        "mediaUrls": ["https://…/a.png"] }],
            "pagination": { "page": 1, "limit": 20, "totalItems": 1, "totalPages": 1,
                            "hasNextPage": false, "hasPrevPage": false }
        }))
        .unwrap();
        let listed = posts.posts[0].clone().listed(None, Vec::new()).unwrap();
        assert_eq!(listed.channels, ["linkedin-A"]);
        assert_eq!(listed.media, 1);
        assert_eq!(listed.created_at, 1_772_373_600_000);
        assert!(!posts.pagination.has_next_page);

        assert_eq!(ms_of("2026-03-01T15:00:00+01:00"), Some(1_772_373_600_000));
        assert_eq!(ms_of("tomorrow"), None);
        assert_eq!(
            iso_of(1_772_373_600_000).as_deref(),
            Some("2026-03-01T14:00:00.000Z")
        );
    }

    #[test]
    fn reads_publoras_status_in_our_words() {
        assert_eq!(Status::of_publora("draft"), Some(Status::Draft));
        assert_eq!(
            Status::of_publora("partially_published"),
            Some(Status::PartiallyPublished)
        );
        assert_eq!(Status::of_publora("archived"), None);
        assert!(Status::Draft.editable() && Status::Scheduled.editable());
        assert!(!Status::Published.editable() && !Status::Processing.editable());
    }

    #[test]
    fn sorts_files_as_publora_takes_them() {
        assert_eq!(MediumKind::of("image/PNG"), Some(MediumKind::Image));
        assert_eq!(MediumKind::of("video/mp4"), Some(MediumKind::Video));
        assert_eq!(
            MediumKind::of("application/pdf"),
            Some(MediumKind::Document)
        );
        assert_eq!(MediumKind::of("text/plain"), None);
    }

    #[test]
    fn says_which_limits_a_publication_breaks_on_each_platform() {
        let long = "x".repeat(312);
        let says = |content: &str, platforms: &[Platform], media: &[MediumKind]| {
            problems(content, platforms, media)
                .into_iter()
                .map(|problem| (problem.platform, problem.says))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            says(&long, &[Platform::Linkedin, Platform::Twitter], &[]),
            [(
                Platform::Twitter,
                "X takes 280 characters; this is 312".to_string()
            )]
        );
        assert_eq!(
            says("Hi", &[Platform::Twitter], &[MediumKind::Image; 5]),
            [(
                Platform::Twitter,
                "X takes 4 images; this has 5".to_string()
            )]
        );
        assert_eq!(
            says(
                "Hi",
                &[Platform::Linkedin],
                &[MediumKind::Image, MediumKind::Video]
            ),
            [(
                Platform::Linkedin,
                "LinkedIn takes images, a video or a document, one kind at a time".to_string()
            )]
        );
        assert_eq!(
            says("Hi", &[Platform::Instagram], &[]),
            [(
                Platform::Instagram,
                "Instagram needs an image or a video".to_string()
            )]
        );
        assert_eq!(
            says("Hi", &[Platform::Twitter], &[MediumKind::Document]),
            [(Platform::Twitter, "X takes no documents".to_string())]
        );
        assert_eq!(
            says("   ", &[Platform::Linkedin, Platform::Linkedin], &[]),
            [(Platform::Linkedin, "Write something to post".to_string())]
        );
        assert!(says("Hi", &[Platform::Linkedin], &[MediumKind::Document]).is_empty());
        let facebook = "x".repeat(63_207);
        assert_eq!(
            says(&facebook, &[Platform::Facebook], &[]),
            [(
                Platform::Facebook,
                "Facebook takes 63,206 characters; this is 63207".to_string()
            )]
        );
    }

    #[test]
    fn says_how_much_more_text_each_platform_takes() {
        let text = "é".repeat(312);
        assert_eq!(
            room(&text, &[Platform::Linkedin, Platform::Twitter]),
            vec![
                Room {
                    platform: Platform::Linkedin,
                    takes: 3_000,
                    left: 2_688
                },
                Room {
                    platform: Platform::Twitter,
                    takes: 280,
                    left: -32
                },
            ]
        );
        assert_eq!(
            room("", &[Platform::Twitter, Platform::Twitter]),
            vec![Room {
                platform: Platform::Twitter,
                takes: 280,
                left: 280
            }]
        );
    }

    #[test]
    fn says_when_a_publication_can_be_scheduled() {
        let now = 1_772_373_600_000;
        let minute = 60_000;
        assert_eq!(
            when_problem(now - 5 * minute, now),
            Some("That time has passed: pick one ahead")
        );
        assert_eq!(
            when_problem(now, now),
            Some("That time has passed: pick one ahead")
        );
        assert_eq!(
            when_problem(now + 30_000, now),
            Some("Pick a time at least a minute ahead")
        );
        assert_eq!(when_problem(now + minute, now), None);
        assert_eq!(when_problem(now + 2 * 24 * 60 * minute, now), None);
        assert_eq!(
            when_problem(now + LATEST_MS + 1, now),
            Some("Pick a time within a year")
        );
    }

    #[test]
    fn says_why_a_publication_cant_go_out() {
        let publication = |content: &str, channels: &[&str], media: Vec<Medium>| Publication {
            id: "g1".to_string(),
            status: Status::Draft,
            content: content.to_string(),
            channels: channels.iter().map(|each| each.to_string()).collect(),
            scheduled_at: None,
            first_comment: None,
            media,
            posts: Vec::new(),
            idea_id: None,
            ref_ids: Vec::new(),
            tags: Vec::new(),
            created_by: None,
        };
        let photo = Medium {
            id: "m1".to_string(),
            asset_id: None,
            name: None,
            kind: Some(MediumKind::Image),
            mime: None,
            ready: true,
        };

        assert_eq!(
            unsendable(&publication(
                &"x".repeat(312),
                &["linkedin-A", "twitter-B"],
                vec![]
            )),
            Some("It can't go out yet: X takes 280 characters; this is 312".to_string())
        );
        assert_eq!(
            unsendable(&publication("Hi", &["instagram-C"], vec![])),
            Some("It can't go out yet: Instagram needs an image or a video".to_string())
        );
        assert_eq!(
            unsendable(&publication("Hi", &["instagram-C"], vec![photo])),
            None
        );
        assert_eq!(
            unsendable(&publication("Hi", &["linkedin-A", "myspace-D"], vec![])),
            None
        );
    }

    #[test]
    fn says_why_publora_refused_and_what_to_do() {
        let past = r#"{"error":"Scheduled time is in the past.","code":"SCHEDULED_TIME_IN_PAST"}"#;
        assert!(refusal(400, past).contains("pick one ahead"));
        assert_eq!(
            refusal(403, r#"{"error":"Daily post limit reached"}"#),
            "Publora's plan doesn't allow it: Daily post limit reached"
        );
        assert!(refusal(401, "").contains("check it in Settings"));
        assert!(refusal(404, "").contains("no such publication"));
        let not_editable = r#"{"error":"Post is not editable","code":"POST_NOT_EDITABLE"}"#;
        assert!(refusal(400, not_editable).contains("can't be changed now"));
        assert_eq!(
            refusal(400, r#"{"error":"Too long"}"#),
            "Publora refused (400): Too long"
        );
        assert_eq!(refusal(500, "oops"), "Publora refused (500): oops");
    }

    #[test]
    fn groups_thousands() {
        assert_eq!(thousands(280), "280");
        assert_eq!(thousands(3_000), "3,000");
        assert_eq!(thousands(63_206), "63,206");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
