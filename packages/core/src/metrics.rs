//! Metrics (docs/content.md, §4.6): how a publication did on each channel, as Publora reports
//! it, read when shown and never stored: lifetime figures (§8, question 7). Publora reports them
//! for three platforms only, each its own way, which this module reads into one shape,
//! [`Metrics`]:
//!
//! | platform           | Publora's endpoint                          | per call      |
//! | ------------------ | ------------------------------------------- | ------------- |
//! | LinkedIn           | `POST /linkedin-post-statistics`            | one post      |
//! | Mastodon, Bluesky  | `POST /post-statistics`                     | up to 50      |
//! | any other          | none: [`Unmeasured::Unreported`]            |               |
//!
//! A channel's totals are [`ChannelStats`]: LinkedIn's from `POST /linkedin-account-statistics`
//! and `POST /linkedin-followers`, Mastodon's and Bluesky's followers from
//! `POST /profile-statistics`. Each post also gets its address on the platform ([`link`]), which
//! Publora leaves empty.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::channels::Platform;
use crate::text_enum;

/// The most posts one `POST /post-statistics` takes.
pub const PLATFORM_BATCH: usize = 50;

/// How a post did, or a channel's posts together: each figure as the platform counts it, `None`
/// for one it doesn't report (Mastodon has no impressions) or couldn't give just now, never 0 in
/// its place. In JSON:
///
/// ```json
/// { "impressions": 15420, "reach": 8234, "reactions": 456, "comments": 89, "reposts": 23,
///   "quotes": null, "saves": null }
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metrics {
    /// How many times it was shown.
    pub impressions: Option<u64>,
    /// How many people it was shown to, each once.
    pub reach: Option<u64>,
    /// Likes, and LinkedIn's other reactions.
    pub reactions: Option<u64>,
    pub comments: Option<u64>,
    /// Reposts, reshares and boosts.
    pub reposts: Option<u64>,
    /// Posts quoting it.
    pub quotes: Option<u64>,
    /// Bookmarks.
    pub saves: Option<u64>,
}

/// Why a post, or a channel, has no metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmeasured {
    /// It isn't out on the channel yet (or failed there): nothing to count.
    NotOut,
    /// Publora reports no metrics for its platform (X, Threads, Instagram, …).
    Unreported,
    /// Publora has none just now: the post was deleted, the platform didn't answer, or it is
    /// cooling down after too many asks. Worth asking again later.
    Unavailable,
    /// The org's Publora plan doesn't include analytics (a Starter key): Pro does.
    Plan,
}

text_enum!(Unmeasured {
    NotOut => "not-out",
    Unreported => "unreported",
    Unavailable => "unavailable",
    Plan => "plan",
});

/// A publication's post on one channel, with how it did, as the API answers it. In JSON:
///
/// ```json
/// { "channel": "linkedin-Tz9W5i6ZYG", "platform": "linkedin",
///   "link": "https://www.linkedin.com/feed/update/urn:li:share:7123/",
///   "metrics": { "impressions": 15420, … }, "unmeasured": null }
/// ```
///
/// One of `metrics` and `unmeasured` is set, never both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostMetrics {
    /// The channel, as the org's channels name it.
    pub channel: String,
    pub platform: Platform,
    /// Where it is on the platform, once out; `None` before, or where its id alone can't say
    /// ([`link`]).
    pub link: Option<String>,
    pub metrics: Option<Metrics>,
    pub unmeasured: Option<Unmeasured>,
}

impl PostMetrics {
    /// The post on `channel`, how it did.
    pub fn measured(
        channel: &str,
        platform: Platform,
        link: Option<String>,
        metrics: Metrics,
    ) -> Self {
        PostMetrics {
            channel: channel.to_string(),
            platform,
            link,
            metrics: Some(metrics),
            unmeasured: None,
        }
    }

    /// The post on `channel`, with no metrics, and why.
    pub fn unmeasured(
        channel: &str,
        platform: Platform,
        link: Option<String>,
        why: Unmeasured,
    ) -> Self {
        PostMetrics {
            channel: channel.to_string(),
            platform,
            link,
            metrics: None,
            unmeasured: Some(why),
        }
    }
}

/// A publication's metrics, a post per channel, in its channels' order. In JSON:
///
/// ```json
/// { "id": "507f1f77bcf86cd799439011", "posts": [{ "channel": "linkedin-Tz9W5i6ZYG", … }] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationMetrics {
    /// Publora's post group id.
    pub id: String,
    pub posts: Vec<PostMetrics>,
}

/// A channel's totals: its followers, and on LinkedIn, how all its posts did together. In JSON:
///
/// ```json
/// { "channel": "linkedin-Tz9W5i6ZYG", "platform": "linkedin", "followers": 1234,
///   "totals": { "impressions": 45230, … }, "unmeasured": null }
/// ```
///
/// Mastodon and Bluesky have followers and no totals; any other platform, neither, and
/// `unmeasured` says why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChannelStats {
    pub channel: String,
    pub platform: Platform,
    pub followers: Option<u64>,
    pub totals: Option<Metrics>,
    pub unmeasured: Option<Unmeasured>,
}

/// Whether Publora reports metrics for posts on `platform`: LinkedIn, Mastodon and Bluesky.
pub fn measured(platform: Platform) -> bool {
    matches!(
        platform,
        Platform::Linkedin | Platform::Mastodon | Platform::Bluesky
    )
}

/// Where a post is on its platform, from the id the platform gave it (Publora's `postedId`);
/// `None` where that id alone can't say (a Mastodon status needs its server and account; a
/// Threads post, its code), or for an id not in the platform's form.
///
/// | platform   | posted id                                         | link                                                   |
/// | ---------- | ------------------------------------------------- | ------------------------------------------------------ |
/// | `linkedin` | `urn:li:share:7123`                               | `https://www.linkedin.com/feed/update/urn:li:share:7123/` |
/// | `twitter`  | `1790000000000000000`                             | `https://x.com/i/web/status/1790000000000000000`       |
/// | `bluesky`  | `at://did:plc:abc/app.bsky.feed.post/3k2`         | `https://bsky.app/profile/did:plc:abc/post/3k2`        |
/// | `mastodon` | `117232239423110999`                              | none                                                   |
/// | `linkedin` | `mock-g1` (the pretend Publora's)                 | none                                                   |
pub fn link(platform: Platform, posted_id: &str) -> Option<String> {
    match platform {
        Platform::Linkedin if posted_id.starts_with("urn:li:") => {
            Some(format!("https://www.linkedin.com/feed/update/{posted_id}/"))
        }
        Platform::Twitter
            if !posted_id.is_empty() && posted_id.chars().all(|c| c.is_ascii_digit()) =>
        {
            Some(format!("https://x.com/i/web/status/{posted_id}"))
        }
        Platform::Bluesky => {
            // "at://<did>/app.bsky.feed.post/<rkey>": the account and the post's key.
            let (did, rkey) = posted_id
                .strip_prefix("at://")?
                .split_once("/app.bsky.feed.post/")?;
            if did.is_empty() || rkey.is_empty() || rkey.contains('/') {
                return None;
            }
            Some(format!("https://bsky.app/profile/{did}/post/{rkey}"))
        }
        _ => None,
    }
}

// --- Publora's answers ---------------------------------------------------------------------

/// `POST /linkedin-post-statistics` and `POST /linkedin-account-statistics`' answer (asked for
/// `queryTypes: "ALL"`, the account's as a `TOTAL`): `{ "success": true, "metrics": {
/// "IMPRESSION": 15420, "MEMBERS_REACHED": 8234, "RESHARE": 23, "REACTION": 456, "COMMENT": 89
/// }, "cached": true }`. A metric LinkedIn failed to give, or counts as unavailable, is `null`.
#[derive(Debug, Deserialize)]
pub struct LinkedinStatistics {
    pub metrics: LinkedinFigures,
}

/// LinkedIn's five metrics, by Publora's names for them.
#[derive(Debug, Default, Deserialize)]
pub struct LinkedinFigures {
    #[serde(rename = "IMPRESSION")]
    pub impression: Option<i64>,
    #[serde(rename = "MEMBERS_REACHED")]
    pub members_reached: Option<i64>,
    #[serde(rename = "RESHARE")]
    pub reshare: Option<i64>,
    #[serde(rename = "REACTION")]
    pub reaction: Option<i64>,
    #[serde(rename = "COMMENT")]
    pub comment: Option<i64>,
}

impl LinkedinFigures {
    /// In our shape: LinkedIn counts no quotes or saves.
    ///
    /// `{ IMPRESSION: 15420, MEMBERS_REACHED: null, RESHARE: 23, REACTION: 456, COMMENT: 89 }`
    /// → impressions 15420, reach none, reposts 23, reactions 456, comments 89.
    pub fn metrics(&self) -> Metrics {
        Metrics {
            impressions: count(self.impression),
            reach: count(self.members_reached),
            reactions: count(self.reaction),
            comments: count(self.comment),
            reposts: count(self.reshare),
            quotes: None,
            saves: None,
        }
    }
}

/// `POST /post-statistics`' answer: `{ "success": true, "stats": { "<postedId>": { "reactions":
/// 42, "comments": 3, "reposts": 7, "quotes": 1, "saves": 2, "impressions": null, "reach": null,
/// "clicks": null }, "<another>": null } }`, keyed by posted id; `null` for a post with no data
/// right now.
#[derive(Debug, Deserialize)]
pub struct PlatformStatistics {
    pub stats: BTreeMap<String, Option<PlatformFigures>>,
}

/// Mastodon's and Bluesky's counters, every one always there, `null` where the platform has none.
#[derive(Debug, Default, Deserialize)]
pub struct PlatformFigures {
    pub reactions: Option<i64>,
    pub comments: Option<i64>,
    pub reposts: Option<i64>,
    pub quotes: Option<i64>,
    pub saves: Option<i64>,
    pub impressions: Option<i64>,
    pub reach: Option<i64>,
}

impl PlatformFigures {
    /// In our shape, figure for figure.
    pub fn metrics(&self) -> Metrics {
        Metrics {
            impressions: count(self.impressions),
            reach: count(self.reach),
            reactions: count(self.reactions),
            comments: count(self.comments),
            reposts: count(self.reposts),
            quotes: count(self.quotes),
            saves: count(self.saves),
        }
    }
}

/// `POST /linkedin-followers`' answer, for the lifetime: `{ "success": true, "followersCount":
/// 1234, "cached": false }`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedinFollowers {
    pub followers_count: Option<i64>,
}

/// `POST /profile-statistics`' answer: `{ "success": true, "profile": { "followers": 1234,
/// "following": 321, "posts": 987 } }`; `profile` is `null` when there is no data right now.
#[derive(Debug, Deserialize)]
pub struct ProfileStatistics {
    pub profile: Option<Profile>,
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub followers: Option<i64>,
}

/// A count as Publora gives it, kept when it is one: none for `null`, or for a negative, which
/// LinkedIn uses for "unavailable" (-1).
///
/// | given | count |
/// | ----- | ----- |
/// | 42    | 42    |
/// | 0     | 0     |
/// | -1    | none  |
/// | null  | none  |
pub fn count(given: Option<i64>) -> Option<u64> {
    given.and_then(|value| u64::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // Publora reports metrics for LinkedIn, Mastodon and Bluesky only.
    #[test]
    fn knows_which_platforms_are_measured() {
        assert!(measured(Platform::Linkedin));
        assert!(measured(Platform::Mastodon));
        assert!(measured(Platform::Bluesky));
        assert!(!measured(Platform::Twitter));
        assert!(!measured(Platform::Threads));
    }

    // Each platform's link, from the id it gave the post; none where the id can't say.
    #[test]
    fn links_a_post_from_its_id() {
        assert_eq!(
            link(Platform::Linkedin, "urn:li:share:7123").as_deref(),
            Some("https://www.linkedin.com/feed/update/urn:li:share:7123/")
        );
        assert_eq!(
            link(Platform::Twitter, "1790000000000000000").as_deref(),
            Some("https://x.com/i/web/status/1790000000000000000")
        );
        assert_eq!(
            link(Platform::Bluesky, "at://did:plc:abc/app.bsky.feed.post/3k2").as_deref(),
            Some("https://bsky.app/profile/did:plc:abc/post/3k2")
        );
        assert_eq!(link(Platform::Mastodon, "117232239423110999"), None);
        assert_eq!(link(Platform::Linkedin, "mock-g1"), None);
        assert_eq!(link(Platform::Twitter, "mock-g1"), None);
        assert_eq!(link(Platform::Twitter, ""), None);
        assert_eq!(
            link(Platform::Bluesky, "at://did:plc:abc/app.bsky.feed.post/"),
            None
        );
        assert_eq!(link(Platform::Bluesky, "did:plc:abc"), None);
    }

    // LinkedIn's answer, with a metric it failed to give, read into our shape.
    #[test]
    fn reads_linkedins_figures() {
        let answer: LinkedinStatistics = serde_json::from_value(json!({
            "success": false,
            "metrics": { "IMPRESSION": 15420, "MEMBERS_REACHED": null, "RESHARE": 23,
                         "REACTION": 456, "COMMENT": -1 },
            "errors": [{ "metric": "MEMBERS_REACHED", "error": "Failed to fetch metric from LinkedIn" }],
            "cached": false
        }))
        .unwrap();
        assert_eq!(
            answer.metrics.metrics(),
            Metrics {
                impressions: Some(15420),
                reach: None,
                reactions: Some(456),
                comments: None,
                reposts: Some(23),
                quotes: None,
                saves: None,
            }
        );
    }

    // Mastodon's and Bluesky's answer, keyed by posted id, a post with no data as null.
    #[test]
    fn reads_the_other_platforms_figures() {
        let answer: PlatformStatistics = serde_json::from_value(json!({
            "success": true,
            "stats": {
                "at://did:plc:abc/app.bsky.feed.post/3k2": {
                    "reactions": 42, "comments": 3, "reposts": 7, "quotes": 1, "saves": 2,
                    "impressions": null, "reach": null, "clicks": null
                },
                "117232239423110999": null
            }
        }))
        .unwrap();
        let bluesky = answer.stats["at://did:plc:abc/app.bsky.feed.post/3k2"]
            .as_ref()
            .unwrap();
        assert_eq!(bluesky.metrics().reactions, Some(42));
        assert_eq!(bluesky.metrics().saves, Some(2));
        assert_eq!(bluesky.metrics().impressions, None);
        assert!(answer.stats["117232239423110999"].is_none());
    }

    // A post's metrics as the API answers them, and why one has none.
    #[test]
    fn answers_a_posts_metrics_in_json() {
        let out = PostMetrics::measured(
            "linkedin-Tz9W5i6ZYG",
            Platform::Linkedin,
            link(Platform::Linkedin, "urn:li:share:7123"),
            Metrics {
                impressions: Some(100),
                ..Metrics::default()
            },
        );
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(json["platform"], "linkedin");
        assert_eq!(json["metrics"]["impressions"], 100);
        assert_eq!(json["metrics"]["reach"], json!(null));
        assert_eq!(json["unmeasured"], json!(null));

        let waiting =
            PostMetrics::unmeasured("twitter-1", Platform::Twitter, None, Unmeasured::Unreported);
        assert_eq!(
            serde_json::to_value(&waiting).unwrap()["unmeasured"],
            "unreported"
        );
        assert_eq!(Unmeasured::NotOut.as_str(), "not-out");
    }
}
