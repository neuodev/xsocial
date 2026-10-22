//! A ref: a post someone saved as a reference for their own, from any author, as a LinkedIn page
//! that lists posts showed it to the Chrome extension. What a post is as the page shows it
//! ([`Post`]), and the rules a post is saved by ([`is_post_urn`], [`Post::tidy`]), the same on
//! the desktop and the API.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a post shows besides its text, as the page showed it. In JSON, by its `kind`:
///
/// ```json
/// { "kind": "image", "url": "https://media.licdn.com/…", "alt": "graphical user interface" }
/// { "kind": "video", "coverUrl": "https://media.licdn.com/…" }
/// { "kind": "document", "title": "Swipe" }
/// ```
///
/// LinkedIn's image links are signed and stop working after a few weeks, so an old ref's
/// images may no longer load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Media {
    /// A photo; `alt` is LinkedIn's description of it, when it gives one.
    Image { url: String, alt: Option<String> },
    /// A video, by its cover; null when the page had not drawn it yet.
    Video { cover_url: Option<String> },
    /// A document (a carousel of pages), by its title; null when it shows none.
    Document { title: Option<String> },
}

/// Who wrote a post, as the page names them; any of it unknown. In JSON:
///
/// ```json
/// { "name": "Recruitera", "url": "https://www.linkedin.com/company/recruitera-ai/posts",
///   "pictureUrl": "https://media.licdn.com/…", "headline": "5,818 followers" }
/// ```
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_media_by_its_kind_and_refuses_an_unknown_one() {
        let video: Media =
            serde_json::from_str(r#"{"kind":"video","coverUrl":"https://media.licdn.com/c"}"#)
                .unwrap();
        assert_eq!(
            video,
            Media::Video {
                cover_url: Some("https://media.licdn.com/c".to_string())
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
}
