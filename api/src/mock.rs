//! A pretend Publora, for developing (migrations/0016_mocks.sql): what the API answers in
//! Publora's place for an org that turned it on, which only a local API lets it do
//! ([`allowed_at`]). Nothing goes to Publora or LinkedIn, and no key is needed. Its answers are
//! pure, the clock passed in, and read by the same rules as Publora's own (`Connections`), so
//! the app behaves as it would on Publora's.
//!
//! | asked                | answers                                                             |
//! | -------------------- | ------------------------------------------------------------------- |
//! | connections          | [`CONNECTIONS`]: two LinkedIn accounts, an X one, a Bluesky one to reconnect, and one on a platform we don't publish to |
//! | a key's connections  | the same, and Tom for a key holding "agency" ([`connections_for`]) |
//! | a comment            | `urn:li:comment:(<post>,<now>)`                                     |
//! | a reaction           | done                                                                |
//! | a repost             | `urn:li:share:<now>`                                                |

use xsocial_core::channels::Platform;
use xsocial_core::metrics::Metrics;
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

/// The pretend account only an agency's key reaches, beside [`CONNECTIONS`]: (Publora id, name,
/// username, how it stands).
const AGENCY_CONNECTION: (&str, &str, &str, &str) =
    ("linkedin-mock-tom", "Tom Mock", "tom-mock", "active");

/// What a key's value holds for the pretend Publora to answer it as an agency's: "sk_agency_1".
const AGENCY: &str = "agency";

/// The accounts connected to the pretend Publora, as `GET /platform-connections` answers.
pub fn connections() -> Connections {
    Connections {
        connections: CONNECTIONS.iter().map(pretend_connection).collect(),
    }
}

/// The accounts connected to the pretend Publora of the key `key_value`, for the org's accounts
/// (src/socials.rs): [`CONNECTIONS`] for every key, and Tom too for a key holding [`AGENCY`], so
/// two keys reach Jane, one account.
///
/// | key            | accounts                              |
/// | -------------- | ------------------------------------- |
/// | `sk_mock_1`    | Jane, Acme, Jane's X, Bluesky, MySpace |
/// | `sk_agency_1`  | the same, and Tom                     |
pub fn connections_for(key_value: &str) -> Connections {
    let mut key_connections = connections();
    if key_value.contains(AGENCY) {
        key_connections
            .connections
            .push(pretend_connection(&AGENCY_CONNECTION));
    }
    key_connections
}

/// The pretend account `(platform_id, name, username, status)` as Publora answers one.
fn pretend_connection(
    (platform_id, name, username, status): &(&str, &str, &str, &str),
) -> Connection {
    Connection {
        platform_id: platform_id.to_string(),
        display_name: Some(name.to_string()),
        username: Some(username.to_string()),
        profile_image_url: None,
        profile_url: None,
        connection_status: Some(status.to_string()),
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

/// How the pretend post `posted_id` did on `platform`, the same each time it is asked, as
/// Publora would report it: LinkedIn's five figures, Mastodon's and Bluesky's counters without
/// impressions or reach; none on a platform Publora reports nothing for (X).
///
/// Its impressions are 300 to 2,999, by the post's id (`seed`); the rest follow from them:
///
/// | figure      | of                                        | seed 1,234 → impressions 1,534 |
/// | ----------- | ----------------------------------------- | ------------------------------ |
/// | reach       | 60% of impressions                        | 920                            |
/// | reactions   | 1% to 4% of impressions, by the seed      | 1,534 × 3 / 100 = 46           |
/// | comments    | a sixth of the reactions                  | 7                              |
/// | reposts     | a twelfth of the reactions                | 3                              |
pub fn metrics(platform: Platform, posted_id: &str) -> Option<Metrics> {
    let seed = seed(posted_id);
    let impressions = 300 + seed % 2_700;
    let reactions = impressions * (1 + seed % 4) / 100;
    let counted = Metrics {
        impressions: Some(impressions),
        reach: Some(impressions * 6 / 10),
        reactions: Some(reactions),
        comments: Some(reactions / 6),
        reposts: Some(reactions / 12),
        quotes: None,
        saves: None,
    };
    match platform {
        Platform::Linkedin => Some(counted),
        Platform::Mastodon | Platform::Bluesky => Some(Metrics {
            impressions: None,
            reach: None,
            quotes: Some(0),
            ..counted
        }),
        _ => None,
    }
}

/// How many follow the pretend channel `channel`, by its id as [`metrics`] goes by a post's:
/// 100 to 4,999; `None` for a channel the pretend Publora hasn't.
pub fn followers(channel: &str) -> Option<u64> {
    CONNECTIONS
        .iter()
        .any(|(platform_id, ..)| *platform_id == channel)
        .then(|| 100 + seed(channel) % 4_900)
}

/// A number from `text`, the same for the same text (FNV-1a): what the pretend figures are
/// picked by.
fn seed(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // A pretend post's figures are the same each time, in range, and none on X.
    #[test]
    fn reports_the_same_pretend_figures_each_time() {
        let once = metrics(Platform::Linkedin, "mock-g1").unwrap();
        assert_eq!(metrics(Platform::Linkedin, "mock-g1"), Some(once));
        let impressions = once.impressions.unwrap();
        assert!((300..3_000).contains(&impressions));
        assert_eq!(once.reach, Some(impressions * 6 / 10));
        assert!(once.reactions.unwrap() >= impressions / 100);
        assert_eq!(
            metrics(Platform::Bluesky, "mock-g1").unwrap().impressions,
            None
        );
        assert_eq!(metrics(Platform::Twitter, "mock-g1"), None);
        assert!(followers("linkedin-mock-jane").is_some_and(|count| count >= 100));
        assert_eq!(followers("linkedin-elsewhere"), None);
    }

    #[test]
    fn is_allowed_only_on_this_machine() {
        let host = |url: &str| {
            worker::Url::parse(url)
                .unwrap()
                .host_str()
                .map(str::to_string)
        };
        for local in [
            "http://127.0.0.1:8797/v1/orgs",
            "http://localhost:8797/v1/orgs",
            "http://[::1]:8797/v1/orgs",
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
