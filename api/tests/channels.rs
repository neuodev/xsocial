//! The channels route (src/channels.rs), over HTTP on the real build (packages/testing), reading
//! from a stand-in of Publora (packages/testing/src/publora.rs), never Publora: the org's
//! channels on every platform we publish to, read from Publora each time, and why there are none
//! to read.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), and gives its org a
//! Publora key of its own, so the tests run at once without meeting, and each reads back only
//! what was sent with its key.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::json;

use support::people::{As, Test, text};

/// Saves `key` as `org`'s Publora key, as its admin `by`.
fn save_key(by: &As<'_>, org: &str, key: &str) {
    let saved = by.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
}

/// A member lists the org's channels once an admin saved its Publora key: LinkedIn and X, as
/// Publora has them, without the one on a platform we don't publish to. Each listing asks
/// Publora again, and someone outside the org finds none.
fn lists_the_channels_publora_has(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let channels = format!("/v1/orgs/{org}/channels");

    let none = test.by(&omar).get(&channels);
    assert_eq!(none.status, StatusCode::CONFLICT, "{none:?}");
    assert!(
        text(&none.body["error"]).contains("Publora key"),
        "{none:?}"
    );

    let key = "key-channels";
    save_key(&test.by(&jane), &org, key);
    let listed = test.by(&omar).get(&channels);
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(
        listed.body["channels"],
        json!([
            { "platform": "linkedin", "platformId": "linkedin-jane", "displayName": "Jane Doe",
              "username": "jane", "profileImageUrl": null,
              "profileUrl": "https://linkedin.com/in/jane", "connectionStatus": "active" },
            { "platform": "twitter", "platformId": "twitter-jane", "displayName": null,
              "username": "jane", "profileImageUrl": null, "profileUrl": null,
              "connectionStatus": null },
        ])
    );

    assert_eq!(test.by(&jane).get(&channels).status, StatusCode::OK);
    let asked: Vec<String> = test
        .api
        .publora
        .sent_with(key)
        .iter()
        .map(|sent| format!("{} {}", sent.method, sent.path))
        .collect();
    assert_eq!(
        asked,
        ["GET platform-connections", "GET platform-connections"]
    );

    assert_eq!(test.by(&lina).get(&channels).status, StatusCode::NOT_FOUND);
}

/// When Publora refuses the org's key, the listing says so, in words to act on.
fn says_why_publora_refuses(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    save_key(&test.by(&jane), &org, "refuse-401");

    let refused = test.by(&jane).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{refused:?}");
    assert!(
        text(&refused.body["error"]).contains("rejected the API key"),
        "{refused:?}"
    );
}

fn main() {
    support::people::run(
        16,
        &tests![lists_the_channels_publora_has, says_why_publora_refuses],
    );
}
