//! A ref: a post someone saved as a reference for their own, from any author, as a LinkedIn page
//! that lists posts showed it to the Chrome extension. What a post is as the page shows it
//! ([`Post`]), and the rules a post is saved by ([`is_post_urn`], [`Post::tidy`]), the same on
//! the desktop and the API.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::assets::Kind as AssetKind;
use crate::ideas::ContentTag;
use crate::text_enum;

/// What a post shows besides its text, as the page showed it. In JSON, by its `kind`:
///
/// ```json
/// { "kind": "image", "url": "https://media.licdn.com/…", "alt": "graphical user interface",
///   "assetId": "0192f3a1-…" }
/// { "kind": "video", "coverUrl": "https://media.licdn.com/…", "assetId": null }
/// { "kind": "document", "title": "Swipe" }
/// ```
///
/// LinkedIn's image links are signed and stop working after a few weeks, so a post saved as a
/// ref keeps a copy of each picture in the org's library (`assetId`, a reference asset), which
/// shows in its place; null for one that could not be copied, or saved before copies were kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Media {
    /// A photo; `alt` is LinkedIn's description of it, when it gives one.
    Image {
        url: String,
        alt: Option<String>,
        #[serde(default)]
        asset_id: Option<String>,
    },
    /// A video, by its cover; null when the page had not drawn it yet. The video itself is not
    /// kept: LinkedIn streams it, as no file to fetch.
    Video {
        cover_url: Option<String>,
        #[serde(default)]
        asset_id: Option<String>,
    },
    /// A document (a carousel of pages), by its title; null when it shows none.
    Document { title: Option<String> },
}

/// Who wrote a post, as the page names them; any of it unknown. In JSON:
///
/// ```json
/// { "name": "Recruitera", "url": "https://www.linkedin.com/company/recruitera-ai/posts",
///   "pictureUrl": "https://media.licdn.com/…", "headline": "5,818 followers" }
/// ```
///
/// Their picture is kept by LinkedIn's link only, never copied into the org's library, which is
/// the org's content: a post's own pictures are ([`Media`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Author {
    pub name: Option<String>,
    /// Their profile or company page.
    pub url: Option<String>,
    pub picture_url: Option<String>,
    /// The line under their name: a person's headline, a company's followers.
    pub headline: Option<String>,
}

/// How many reacted, commented and reposted, as the page counted them; each null when it showed
/// no count (LinkedIn hides a zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Counts {
    pub reactions: Option<i64>,
    pub comments: Option<i64>,
    pub reposts: Option<i64>,
}

/// About when a post was posted, as precise as the page said it: "2d" read at 10:00 is
/// `{ at: two days before 10:00, precision: 86400000 }` (a day), in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Posted {
    pub at: i64,
    pub precision: i64,
}

/// A post as a LinkedIn page shows it, to save as a ref. In JSON:
///
/// ```json
/// { "urn": "urn:li:activity:7517177661505503232",
///   "url": "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
///   "author": { "name": "Recruitera", "url": "…", "pictureUrl": "…", "headline": "5,818 followers" },
///   "context": null, "text": "So, have you checked us out yet? 👀\n\nYour recruitment hub…",
///   "media": [{ "kind": "image", "url": "…", "alt": "graphical user interface, application" }],
///   "counts": { "reactions": 6, "comments": null, "reposts": 1 },
///   "posted": { "at": 1792071206994, "precision": 86400000 },
///   "pageUrl": "https://www.linkedin.com/company/recruitera-ai/posts/" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Post {
    /// The post: "urn:li:activity:7517177661505503232".
    pub urn: String,
    /// Its own page on LinkedIn.
    pub url: String,
    pub author: Author,
    /// Why the page showed it, as the line above it says: "Recruitera reposted this".
    pub context: Option<String>,
    /// Its words, lines kept.
    pub text: Option<String>,
    pub media: Vec<Media>,
    pub counts: Counts,
    pub posted: Option<Posted>,
    /// The page it was saved from.
    pub page_url: String,
}

impl Post {
    /// The post with its words trimmed, and each blank one none, as a page may pad them with
    /// spaces and lines: " Recruitera\n" → "Recruitera", "  " → none.
    pub fn tidy(self) -> Post {
        Post {
            author: Author {
                name: filled(self.author.name),
                url: filled(self.author.url),
                picture_url: filled(self.author.picture_url),
                headline: filled(self.author.headline),
            },
            context: filled(self.context),
            text: filled(self.text),
            ..self
        }
    }

    /// The library's files its media's copies are, in its order; none for a post nothing was
    /// copied of.
    ///
    ///   an image a2, a video cover not copied, a document → ["a2"]
    pub fn asset_ids(&self) -> Vec<&str> {
        self.media
            .iter()
            .filter_map(|media| match media {
                Media::Image { asset_id, .. } | Media::Video { asset_id, .. } => {
                    asset_id.as_deref()
                }
                Media::Document { .. } => None,
            })
            .collect()
    }

    /// Why it can't be saved, or `None` when it can: a URN that is not a LinkedIn post's, or a
    /// time not rounded to a positive unit.
    pub fn problem(&self) -> Option<String> {
        if !is_post_urn(&self.urn) {
            return Some(format!(
                "{} is not a LinkedIn post: give its URN, e.g. urn:li:activity:7517177661505503232",
                self.urn
            ));
        }
        if self.posted.is_some_and(|posted| posted.precision <= 0) {
            return Some(
                "the post's time has no precision: give the unit it is rounded to".to_string(),
            );
        }
        None
    }
}

/// Whether `urn` is a LinkedIn post's: an activity, a ugcPost or a share, by its number.
///
/// | urn                                   | a post's |
/// | ------------------------------------- | -------- |
/// | `urn:li:activity:7517177661505503232` | yes      |
/// | `urn:li:ugcPost:7517177661505503232`  | yes      |
/// | `7517177661505503232`                 | no       |
/// | `urn:li:activity:abc`                 | no       |
pub fn is_post_urn(urn: &str) -> bool {
    let id = ["urn:li:activity:", "urn:li:ugcPost:", "urn:li:share:"]
        .iter()
        .find_map(|prefix| urn.strip_prefix(prefix));
    id.is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Words as kept: trimmed, and none when blank. " Open with a question. " → "Open with a
/// question."; "  " → none.
pub fn filled(words: Option<String>) -> Option<String> {
    words
        .map(|words| words.trim().to_string())
        .filter(|words| !words.is_empty())
}

/// What a ref is (docs/content.md, §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A LinkedIn post: captured by the agent from a page the user sent, or a lead's activity.
    LinkedinPost,
    /// A web page, by its address, its text kept to read again.
    Link,
    /// A quote or a thought, with where it comes from if said.
    Text,
    /// A file of the org's library, of any kind (a screenshot of a post, a blog page's picture,
    /// a video, a PDF), with what it is, a related address and where it comes from, as the user
    /// says.
    File,
}

text_enum!(Kind {
    LinkedinPost => "linkedin-post",
    Link => "link",
    Text => "text",
    File => "file",
});

/// A file ref's file, as the library holds it: its name, what it is, its type and its size. In
/// JSON: `{ "name": "pricing.png", "kind": "image", "mime": "image/png", "bytes": 48213 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefFile {
    pub name: String,
    pub kind: AssetKind,
    pub mime: String,
    pub bytes: i64,
}

/// A ref, of any kind, as the API answers it: what only a post has is empty for a link or a
/// text, and what only a link has, for the others. In JSON, a post's (the fields of a [`Post`],
/// as before refs had kinds):
///
/// ```json
/// { "id": "…", "kind": "linkedin-post", "urn": "urn:li:activity:7517177661505503232",
///   "url": "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
///   "author": { "name": "Jane Doe", … }, "context": "Jane Doe commented on this",
///   "text": "So, have you checked us out yet?", "media": [], "counts": { … }, "posted": null,
///   "title": null, "site": null, "imageUrl": null, "pageLength": null,
///   "pageUrl": null, "activityId": "…", "note": "Jane Doe commented: Great point.",
///   "tags": [{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }],
///   "savedBy": "<user>", "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
///
/// a link's: `"kind": "link", "urn": null, "url": "https://acme.com/hiring", "text": "How we
/// hire" (its description), "title": "Hiring at Acme", "site": "Acme", "imageUrl": "…",
/// "pageLength": 12400`; a text's: `"kind": "text", "url": null` (or its source), `"text": "Hire
/// slowly, fire fast."`; a file's: `"kind": "file", "assetId": "…", "file": { "name":
/// "pricing.png", "kind": "image", … }, "title": "Stripe's pricing page", "url":
/// "https://stripe.com/pricing"` (a related address, if said), `"source": "Stripe's blog"`
/// (where it comes from, if said).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub id: String,
    pub kind: Kind,
    /// A post's URN; `None` for a link, a text or a file.
    pub urn: Option<String>,
    /// A post's own page, a link's page, where a text comes from, or an address a file goes
    /// with (`None` if not said).
    pub url: Option<String>,
    /// A file's, in the org's library (its purpose `reference`); `None` for any other kind.
    pub asset_id: Option<String>,
    /// A file's file: its name, kind, type and size; `None` for any other kind.
    pub file: Option<RefFile>,
    /// Where a file comes from, as the user says it: "Stripe's blog", "Jane Doe on LinkedIn";
    /// `None` if not said, and for any other kind.
    pub source: Option<String>,
    /// A post's author; all `None` for a link or a text.
    pub author: Author,
    /// Why a page showed a post ("Recruitera reposted this"), or which lead did what with it
    /// ("Jane Doe commented on this").
    pub context: Option<String>,
    /// A post's words, a link's description, a text's words.
    pub text: Option<String>,
    pub media: Vec<Media>,
    pub counts: Counts,
    pub posted: Option<Posted>,
    /// A link's page as it names itself: its title, its site, its picture; a file's title is
    /// what it is, as the user says it.
    pub title: Option<String>,
    pub site: Option<String>,
    pub image_url: Option<String>,
    /// How many characters of a link's page were kept as text, to read again; `None` when none
    /// could be.
    pub page_length: Option<i64>,
    /// The page the extension last saved a post from; `None` for one saved otherwise.
    pub page_url: Option<String>,
    /// The lead's activity a post was saved from; `None` for one saved otherwise, or once the
    /// activity is gone (its lead removed).
    pub activity_id: Option<String>,
    /// Why it was saved, what to take from it: one note, the org's.
    pub note: Option<String>,
    /// Its content tags, by name.
    pub tags: Vec<ContentTag>,
    /// The member who saved it first.
    pub saved_by: String,
    pub created_at: i64,
    /// When it was last brought up to date: saved again, or a page showed it again.
    pub updated_at: i64,
}

/// Refs to save at once (`POST /v1/orgs/<org>/refs/add`): leads' activities, links whose pages
/// were read, and texts, each with a note if given, and the content tags to put on them all.
/// In JSON:
///
/// ```json
/// { "activities": [{ "id": "…", "note": "How she opens" }],
///   "links": [{ "url": "https://acme.com/hiring", "title": "Hiring at Acme", "site": "Acme",
///               "imageUrl": null, "description": null, "page": "Hiring at Acme\n\nWe…",
///               "note": null }],
///   "texts": [{ "text": "Hire slowly, fire fast.", "url": null, "note": null }],
///   "files": [{ "assetId": "…", "title": "Stripe's pricing page",
///               "url": "https://stripe.com/pricing", "source": "Stripe's blog", "note": null }],
///   "tagIds": ["…"] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRefs {
    #[serde(default)]
    pub activities: Vec<NewActivityRef>,
    #[serde(default)]
    pub links: Vec<NewLink>,
    #[serde(default)]
    pub texts: Vec<NewText>,
    #[serde(default)]
    pub files: Vec<NewFile>,
    /// The org's content tags to put on every ref saved, by id.
    #[serde(default)]
    pub tag_ids: Vec<String>,
}

/// A lead's activity to save: a post as itself; a comment or reaction as the post it was on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewActivityRef {
    /// The activity's id, as the feed and a lead's activities give it.
    pub id: String,
    /// Why it is saved; for a comment, the comment when none is given.
    #[serde(default)]
    pub note: Option<String>,
}

/// A web page to save, as it was read: what it names itself, and its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLink {
    /// Its address, "https://…".
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    /// Its site's name: "Acme", "The Verge".
    #[serde(default)]
    pub site: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    /// The line it describes itself in.
    #[serde(default)]
    pub description: Option<String>,
    /// Its readable text, to read again later; `None` when none could be read.
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A quote or a thought to save.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewText {
    pub text: String,
    /// Where it comes from, if said: "https://…".
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A file of the org's library (an image, a video, a PDF…) to save as a ref, with what the user
/// says of it, each part optional. One file is one ref: saved again, it is brought up to date
/// (what is given replaces what was kept; what is left out keeps it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewFile {
    /// The file, by its id in the library.
    pub asset_id: String,
    /// What it is: "Stripe's pricing page", "Jane's post on hiring".
    #[serde(default)]
    pub title: Option<String>,
    /// An address it goes with: the post, the blog page, "https://…".
    #[serde(default)]
    pub url: Option<String>,
    /// Where it comes from: "Stripe's blog", "Jane Doe on LinkedIn".
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// What to change of a file ref (`PUT /v1/orgs/<org>/refs/<id>`): each part given replaces
/// what it had, an empty one takes it off, and one left out keeps it. In JSON:
///
/// ```json
/// { "title": "Stripe's pricing page", "url": "", "source": "Stripe's blog" }
/// ```
///
/// gives it that title and source and takes its address off. A post, a link and a text are as
/// they were saved: only a file's are the user's to write.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefChange {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

/// A ref's media, from what a lead's activity holds of its post (`crate::media`): each photo, each
/// video by its cover, and a document once, by its card's title. A link's card (an article, a
/// job) has no place among a post's media, and is left out.
///
/// | activity's media                                | ref's media                         |
/// | ----------------------------------------------- | ----------------------------------- |
/// | photo a, photo b                                | image a, image b                    |
/// | video cover c                                   | video c                             |
/// | pages p1, p2, card document "Swipe"             | document "Swipe"                    |
/// | card article "Physical AI explained"            | (none)                              |
pub fn media_of(media: &crate::media::Media) -> Vec<Media> {
    use crate::media::{CardKind, ImageKind};

    let mut kept: Vec<Media> = media
        .images
        .iter()
        .filter_map(|image| match image.kind {
            ImageKind::Photo => Some(Media::Image {
                url: image.url.clone(),
                alt: None,
                asset_id: None,
            }),
            ImageKind::Video => Some(Media::Video {
                cover_url: Some(image.url.clone()),
                asset_id: None,
            }),
            ImageKind::Page => None,
        })
        .collect();
    let paged = media
        .images
        .iter()
        .any(|image| image.kind == ImageKind::Page);
    let document = media
        .card
        .as_ref()
        .filter(|card| card.kind == CardKind::Document);
    if paged || document.is_some() {
        kept.push(Media::Document {
            title: document.map(|card| card.title.clone()),
        });
    }
    kept
}

/// The URN of the LinkedIn post a link, or a comment's URN, names: the first of an activity, a
/// ugcPost or a share, by its number; `None` when it names none.
///
/// | in                                                                       | urn                         |
/// | ------------------------------------------------------------------------ | --------------------------- |
/// | `https://www.linkedin.com/feed/update/urn:li:activity:7348743038074089472/` | `urn:li:activity:7348743038074089472` |
/// | `https://www.linkedin.com/posts/jane_hiring-activity-7348743038074089472-AbCd` | `urn:li:activity:7348743038074089472` |
/// | `urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)`        | `urn:li:ugcPost:7516386688269733891` |
/// | `https://www.linkedin.com/in/jane-doe/`, `activity-x`                     | `None`                      |
pub fn post_urn_in(text: &str) -> Option<String> {
    let markers = [
        ("activity:", "activity"),
        ("activity-", "activity"),
        ("ugcPost:", "ugcPost"),
        ("ugcPost-", "ugcPost"),
        ("share:", "share"),
        ("share-", "share"),
    ];
    markers
        .iter()
        .flat_map(|(marker, kind)| {
            text.match_indices(marker).filter_map(move |(at, _)| {
                let rest = &text[at + marker.len()..];
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                (digits > 0).then(|| (at, format!("urn:li:{kind}:{}", &rest[..digits])))
            })
        })
        .min_by_key(|(at, _)| *at)
        .map(|(_, urn)| urn)
}

/// A page of refs, the latest saved first, and the id of the next page's first; `None` after
/// the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RefPage {
    pub refs: Vec<Ref>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // A post's copies in the library: its pictures in order; a picture not copied, and a
    // document, have none.
    #[test]
    fn names_the_library_files_a_post_keeps() {
        let post: Post = serde_json::from_value(serde_json::json!({
            "urn": "urn:li:activity:1", "url": "https://www.linkedin.com/feed/update/urn:li:activity:1/",
            "author": { "name": "Recruitera", "url": null, "pictureUrl": "p", "headline": null },
            "context": null, "text": null,
            "media": [{ "kind": "image", "url": "i", "alt": null, "assetId": "a2" },
                      { "kind": "video", "coverUrl": "c" },
                      { "kind": "document", "title": "Swipe" }],
            "counts": { "reactions": null, "comments": null, "reposts": null },
            "posted": null, "pageUrl": "https://www.linkedin.com/company/recruitera-ai/posts/"
        }))
        .unwrap();

        assert_eq!(post.asset_ids(), ["a2"]);
    }

    #[test]
    fn reads_media_by_its_kind_and_refuses_an_unknown_one() {
        let video: Media =
            serde_json::from_str(r#"{"kind":"video","coverUrl":"https://media.licdn.com/c"}"#)
                .unwrap();
        assert_eq!(
            video,
            Media::Video {
                cover_url: Some("https://media.licdn.com/c".to_string()),
                asset_id: None,
            }
        );
        assert!(serde_json::from_str::<Media>(r#"{"kind":"poll"}"#).is_err());
        assert!(
            serde_json::from_str::<Media>(r#"{"kind":"document","title":"Swipe","pages":3}"#)
                .is_err()
        );
    }

    #[test]
    fn saves_only_a_posts_urn_and_a_positive_precision() {
        let post = |urn: &str, precision: i64| Post {
            urn: urn.to_string(),
            url: "https://www.linkedin.com/feed/update/x".to_string(),
            author: Author::default(),
            context: Some("  ".to_string()),
            text: Some(" Hi\n".to_string()),
            media: Vec::new(),
            counts: Counts::default(),
            posted: Some(Posted { at: 1, precision }),
            page_url: "https://www.linkedin.com/feed/".to_string(),
        };

        assert_eq!(post("urn:li:activity:1", 60_000).problem(), None);
        assert!(post("7517177661505503232", 60_000).problem().is_some());
        assert!(post("urn:li:share:abc", 60_000).problem().is_some());
        assert!(post("urn:li:ugcPost:1", 0).problem().is_some());
        let tidy = post("urn:li:activity:1", 60_000).tidy();
        assert_eq!((tidy.context, tidy.text.as_deref()), (None, Some("Hi")));
    }

    #[test]
    fn finds_the_post_a_link_or_a_comments_urn_names() {
        let cases = [
            (
                "https://www.linkedin.com/feed/update/urn:li:activity:7348743038074089472/",
                Some("urn:li:activity:7348743038074089472"),
            ),
            (
                "https://www.linkedin.com/posts/jane_hiring-activity-7348743038074089472-AbCd",
                Some("urn:li:activity:7348743038074089472"),
            ),
            (
                "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
                Some("urn:li:ugcPost:7516386688269733891"),
            ),
            (
                "https://www.linkedin.com/feed/update/urn:li:share:7/?commentUrn=urn:li:comment:(activity:9,1)",
                Some("urn:li:share:7"),
            ),
            ("https://www.linkedin.com/in/jane-doe/", None),
            ("https://www.linkedin.com/posts/activity-x", None),
        ];
        for (text, urn) in cases {
            assert_eq!(post_urn_in(text).as_deref(), urn, "{text}");
        }
    }

    #[test]
    fn keeps_of_an_activitys_media_what_a_post_shows() {
        use crate::media::{Card, CardKind, Image, ImageKind};

        let image = |kind: ImageKind, url: &str| Image {
            kind,
            url: url.to_string(),
            width: None,
            height: None,
        };
        let card = |kind: CardKind, title: &str| Card {
            kind,
            title: title.to_string(),
            subtitle: None,
            url: None,
            image: None,
        };
        let held = crate::media::Media {
            images: vec![
                image(ImageKind::Photo, "a"),
                image(ImageKind::Video, "c"),
                image(ImageKind::Page, "p1"),
                image(ImageKind::Page, "p2"),
            ],
            card: Some(card(CardKind::Document, "Swipe")),
        };
        assert_eq!(
            media_of(&held),
            [
                Media::Image {
                    url: "a".to_string(),
                    alt: None,
                    asset_id: None
                },
                Media::Video {
                    cover_url: Some("c".to_string()),
                    asset_id: None,
                },
                Media::Document {
                    title: Some("Swipe".to_string())
                },
            ]
        );
        let linked = crate::media::Media {
            images: Vec::new(),
            card: Some(card(CardKind::Article, "Physical AI explained")),
        };
        assert_eq!(media_of(&linked), []);
    }

    #[test]
    fn reads_refs_to_add_with_only_what_each_needs() {
        let added: NewRefs = serde_json::from_str(
            r#"{ "activities": [{ "id": "a" }], "texts": [{ "text": "Hire slowly" }] }"#,
        )
        .unwrap();
        assert_eq!(added.activities.len(), 1);
        assert!(added.links.is_empty() && added.files.is_empty() && added.tag_ids.is_empty());
        let file: NewRefs =
            serde_json::from_str(r#"{ "files": [{ "assetId": "a", "source": "Stripe's blog" }] }"#)
                .unwrap();
        let file = file.files.first().cloned();
        assert_eq!(file.as_ref().map(|file| file.asset_id.as_str()), Some("a"));
        assert_eq!(file.and_then(|file| file.title), None);
        assert!(serde_json::from_str::<RefChange>(r#"{ "alt": "x" }"#).is_err());
        assert_eq!(added.texts.first().map(|text| text.url.clone()), Some(None));
        assert!(serde_json::from_str::<NewRefs>(r#"{ "urls": [] }"#).is_err());
    }
}
