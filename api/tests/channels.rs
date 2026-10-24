//! The channels route (src/channels.rs), over HTTP on the real build (packages/testing), reading
//! from a stand-in of Publora (packages/testing/src/publora.rs), never Publora: the org's
//! channels on every platform we publish to, read from Publora each time, whose each is, and why
//! there are none to read.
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
              "profileUrl": "https://linkedin.com/in/jane", "connectionStatus": "active",
              "owner": null },
            { "platform": "twitter", "platformId": "twitter-jane", "displayName": null,
              "username": "jane", "profileImageUrl": null, "profileUrl": null,
              "connectionStatus": null, "owner": null },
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

/// Whose each channel is: a member takes one nobody has as theirs and lets it go, but gives
/// none to the org or another; an admin gives any to the org or a member of it, not to someone
/// outside it; a channel the org's Publora hasn't isn't found. The listing says whose each is.
fn keeps_whose_each_channel_is(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    test.by(&lina).org("Elsewhere");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    save_key(&test.by(&jane), &org, "key-owners");
    let owner = |channel: &str| format!("/v1/orgs/{org}/channels/{channel}/owner");
    let omars = json!({ "owner": { "kind": "member", "memberId": omar.id } });

    // Omar takes LinkedIn as his own; the listing says so.
    let taken = test.by(&omar).put(&owner("linkedin-jane"), omars.clone());
    assert_eq!(taken.status, StatusCode::OK, "{taken:?}");
    assert_eq!(taken.body["owner"], omars["owner"]);
    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(listed.body["channels"][0]["owner"], omars["owner"]);
    assert_eq!(listed.body["channels"][1]["owner"], json!(null));

    // He gives nothing to the org, nor takes what is the org's; Jane, an admin, does.
    let to_org = json!({ "owner": { "kind": "org" } });
    let refused = test.by(&omar).put(&owner("twitter-jane"), to_org.clone());
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{refused:?}");
    let given = test.by(&jane).put(&owner("twitter-jane"), to_org.clone());
    assert_eq!(given.body["owner"], to_org["owner"]);
    let taken_back = test.by(&omar).put(&owner("twitter-jane"), omars.clone());
    assert_eq!(taken_back.status, StatusCode::FORBIDDEN, "{taken_back:?}");

    // Not to someone outside the org; not on a channel Publora hasn't.
    let outsider = json!({ "owner": { "kind": "member", "memberId": lina.id } });
    let stranger = test.by(&jane).put(&owner("linkedin-jane"), outsider);
    assert_eq!(stranger.status, StatusCode::BAD_REQUEST, "{stranger:?}");
    let missing = test.by(&jane).put(&owner("linkedin-gone"), to_org);
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{missing:?}");

    // Omar lets his go: nobody's again.
    let gone = test
        .by(&omar)
        .put(&owner("linkedin-jane"), json!({ "owner": null }));
    assert_eq!(gone.body["owner"], json!(null));
    assert_eq!(
        test.by(&lina)
            .put(&owner("linkedin-jane"), json!({ "owner": null }))
            .status,
        StatusCode::NOT_FOUND
    );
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

/// With the mocked Publora on (as an admin turns it on, on a local API), the org's channels and
/// LinkedIn connections are the pretend ones, with no key saved. Turned off again, each member's
/// chosen LinkedIn account, one of the pretend ones, is forgotten, and there is no Publora again
/// until a key is saved.
fn lists_the_mocked_publoras_channels(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let settings = format!("/v1/orgs/{org}/settings");
    let mock = |on: bool| json!({ "mockPublora": on });

    assert_eq!(
        test.by(&omar).put(&settings, mock(true)).status,
        StatusCode::FORBIDDEN
    );
    let on = test.by(&jane).put(&settings, mock(true));
    assert_eq!(on.status, StatusCode::OK, "{on:?}");
    assert_eq!(on.body["mockPublora"], true);

    let listed = test.by(&omar).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    let ids: Vec<String> = listed.body["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|channel| text(&channel["platformId"]))
        .collect();
    assert_eq!(
        ids,
        [
            "linkedin-mock-jane",
            "linkedin-mock-acme",
            "twitter-mock-jane",
            "bluesky-mock-jane"
        ]
    );
    let connections = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/publora/connections"));
    assert_eq!(connections.body["connections"].as_array().unwrap().len(), 2);

    let me = format!("/v1/orgs/{org}/me/settings");
    let chosen = test
        .by(&omar)
        .put(&me, json!({ "publoraPlatform": "linkedin-mock-jane" }));
    assert_eq!(chosen.status, StatusCode::OK, "{chosen:?}");
    assert_eq!(
        test.by(&jane).put(&settings, mock(false)).status,
        StatusCode::OK
    );
    assert_eq!(
        test.by(&omar).get(&me).body["publoraPlatform"],
        serde_json::Value::Null
    );
    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/channels"))
            .status,
        StatusCode::CONFLICT
    );
}

fn main() {
    support::people::run(
        16,
        &tests![
            lists_the_channels_publora_has,
            keeps_whose_each_channel_is,
            says_why_publora_refuses,
            lists_the_mocked_publoras_channels
        ],
    );
}
