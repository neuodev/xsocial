//! Channels (docs/content.md, §4.4): the social accounts connected to the org's Publora, which
//! its publications go out on. Publora keeps them, and we store nothing of them: a [`Channel`]
//! is one of Publora's connections as it answers it, with the platform it is on ([`Platform`],
//! read from Publora's id by [`Platform::of`]).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::publora::Connection;
use crate::text_enum;

/// One of the org's channels, as the API answers it and the desktop reads it: Publora's
/// connection, its fields as Publora names them, beside its platform. In JSON:
///
/// ```json
/// { "platform": "linkedin", "platformId": "linkedin-Tz9W5i6ZYG", "displayName": "Jane Doe",
///   "username": "jane", "profileImageUrl": null, "profileUrl": "https://linkedin.com/in/jane",
///   "connectionStatus": "active" }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub platform: Platform,
    #[serde(flatten)]
    pub connection: Connection,
}

/// A platform Publora publishes to, by the name Publora's ids start with: X is `twitter`, as
/// in "twitter-123456789".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Linkedin,
    Twitter,
    Threads,
    Bluesky,
    Mastodon,
    Instagram,
    Facebook,
    Tiktok,
    Youtube,
    Pinterest,
    Telegram,
}

text_enum!(Platform {
    Linkedin => "linkedin",
    Twitter => "twitter",
    Threads => "threads",
    Bluesky => "bluesky",
    Mastodon => "mastodon",
    Instagram => "instagram",
    Facebook => "facebook",
    Tiktok => "tiktok",
    Youtube => "youtube",
    Pinterest => "pinterest",
    Telegram => "telegram",
});

/// Every platform, in the order `text_enum!` names them.
pub const PLATFORMS: [Platform; 11] = [
    Platform::Linkedin,
    Platform::Twitter,
    Platform::Threads,
    Platform::Bluesky,
    Platform::Mastodon,
    Platform::Instagram,
    Platform::Facebook,
    Platform::Tiktok,
    Platform::Youtube,
    Platform::Pinterest,
    Platform::Telegram,
];

impl Platform {
    /// The platform a Publora connection is on, from its id: what comes before the first dash,
    /// with something after it. `None` for a platform we don't publish to yet, which the org's
    /// channels leave out until we do.
    ///
    /// | platform id           | platform   |
    /// | --------------------- | ---------- |
    /// | `linkedin-Tz9W5i6ZYG` | `linkedin` |
    /// | `twitter-123456789`   | `twitter`  |
    /// | `linkedin-`           | none       |
    /// | `myspace-1`           | none       |
    /// | `linkedin`            | none       |
    pub fn of(platform_id: &str) -> Option<Platform> {
        let (name, account) = platform_id.split_once('-')?;
        if account.is_empty() {
            return None;
        }
        PLATFORMS
            .into_iter()
            .find(|platform| platform.as_str() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_platform_before_the_dash() {
        assert_eq!(
            Platform::of("linkedin-Tz9W5i6ZYG"),
            Some(Platform::Linkedin)
        );
        assert_eq!(Platform::of("twitter-123456789"), Some(Platform::Twitter));
        // Only the first dash ends the platform; the account's id may hold more.
        assert_eq!(Platform::of("bluesky-did-plc-1"), Some(Platform::Bluesky));
        for unknown in ["linkedin-", "linkedin", "myspace-1", "LinkedIn-1", ""] {
            assert_eq!(Platform::of(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn names_every_platform_once() {
        let mut names: Vec<&str> = PLATFORMS.iter().map(|platform| platform.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PLATFORMS.len());
        for platform in PLATFORMS {
            let id = format!("{}-1", platform.as_str());
            assert_eq!(Platform::of(&id), Some(platform));
        }
    }
}
