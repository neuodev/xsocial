//! A pretend Publora, for developing (migrations/0016_mocks.sql): what the API answers in
//! Publora's place for an org that turned it on, which only a local API lets it do
//! ([`allowed_at`]). Nothing goes to Publora or LinkedIn, and no key is needed. Its answers are
//! pure, the clock passed in, and read by the same rules as Publora's own (`Connections`), so
//! the app behaves as it would on Publora's.
//!
//! | asked                | answers                                                             |
//! | -------------------- | ------------------------------------------------------------------- |
//! | connections          | [`CONNECTIONS`]: two LinkedIn accounts, an X one, a Bluesky one to reconnect, and one on a platform we don't publish to |
//! | a comment            | `urn:li:comment:(<post>,<now>)`                                     |
//! | a reaction           | done                                                                |
//! | a repost             | `urn:li:share:<now>`                                                |

use xsocial_core::publora::{Connection, Connections, Target};

/// Whether an API reached at `host` lets an org turn the mock on: only a local one, which
/// `wrangler dev` (`pnpm api dev`, the tests) serves on this machine. The deployed API is only
/// ever reached at its own domain, as Cloudflare routes requests to it by their host, so it
/// refuses; its database, changed only through its routes, never holds the mock on, which is
/// why the publisher can trust the stored setting without asking where it runs.
///
/// | host                         | allowed |
/// | ---------------------------- | ------- |
/// | `127.0.0.1`, `localhost`     | yes     |
/// | `[::1]`                      | yes     |
/// | `api.xsocial.ahmedghait.com` | no      |
/// | none                         | no      |
pub fn allowed_at(host: Option<&str>) -> bool {
    matches!(host, Some("127.0.0.1" | "localhost" | "[::1]"))
}

/// The pretend accounts: (Publora id, name, username, how it stands).
const CONNECTIONS: [(&str, &str, &str, &str); 5] = [
    ("linkedin-mock-jane", "Jane Mock", "jane-mock", "active"),
    ("linkedin-mock-acme", "Acme Mock", "acme-mock", "active"),
    ("twitter-mock-jane", "Jane Mock", "janemock", "active"),
    (
        "bluesky-mock-jane",
        "Jane Mock",
        "janemock.bsky.social",
        "reconnect_required",
    ),
    ("myspace-mock-jane", "Jane Mock", "janemock", "active"),
];

/// The accounts connected to the pretend Publora, as `GET /platform-connections` answers.
pub fn connections() -> Connections {
    Connections {
        connections: CONNECTIONS
            .iter()
            .map(|(platform_id, name, username, status)| Connection {
                platform_id: platform_id.to_string(),
                display_name: Some(name.to_string()),
                username: Some(username.to_string()),
                profile_image_url: None,
                profile_url: None,
                connection_status: Some(status.to_string()),
            })
            .collect(),
    }
}

/// The URN of a comment made at `target` at `now`: under the post, numbered by the moment, as
/// LinkedIn numbers its own. A post's `urn:li:activity:1` at 1792000000000 is
/// `urn:li:comment:(urn:li:activity:1,1792000000000)`.
pub fn comment(target: &Target, now: i64) -> String {
    format!("urn:li:comment:({},{now})", target.posted_id)
}

/// The URN of a repost made at `now`: `urn:li:share:1792000000000`.
pub fn repost(now: i64) -> String {
    format!("urn:li:share:{now}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::channels::Platform;

    #[test]
    fn is_allowed_only_on_this_machine() {
        let host = |url: &str| {
            worker::Url::parse(url)
                .unwrap()
                .host_str()
                .map(str::to_string)
        };
        for local in [
            "http://127.0.0.1:8787/v1/orgs",
            "http://localhost:8787/v1/orgs",
            "http://[::1]:8787/v1/orgs",
        ] {
            assert!(allowed_at(host(local).as_deref()), "{local}");
        }
        for deployed in [
            "https://api.xsocial.ahmedghait.com/v1/orgs",
            "https://xsocial-api.example.workers.dev/v1/orgs",
            "https://127.0.0.1.example.com/v1/orgs",
        ] {
            assert!(!allowed_at(host(deployed).as_deref()), "{deployed}");
        }
        assert!(!allowed_at(None));
    }

    #[test]
    fn has_channels_on_the_platforms_we_publish_to_and_one_to_reconnect() {
        let platforms: Vec<Platform> = connections()
            .channels()
            .iter()
            .map(|channel| channel.platform)
            .collect();
        assert_eq!(
            platforms,
            [
                Platform::Linkedin,
                Platform::Linkedin,
                Platform::Twitter,
                Platform::Bluesky
            ]
        );
        let reconnect = connections()
            .channels()
            .into_iter()
            .filter(|channel| {
                channel.connection.connection_status.as_deref() == Some("reconnect_required")
            })
            .count();
        assert_eq!(reconnect, 1);
        assert_eq!(connections().linkedin().len(), 2);
    }

    #[test]
    fn numbers_what_it_makes_by_the_moment() {
        let post = Target {
            posted_id: "urn:li:activity:1".to_string(),
            parent_comment: None,
        };
        assert_eq!(
            comment(&post, 1_792_000_000_000),
            "urn:li:comment:(urn:li:activity:1,1792000000000)"
        );
        assert_eq!(repost(1_792_000_000_000), "urn:li:share:1792000000000");
    }
}
