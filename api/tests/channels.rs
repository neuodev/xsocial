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

/// Saves `key` as `org`'s Publora key, as its admin `admin`.
fn save_key(admin: &As<'_>, org: &str, key: &str) {
    let saved_key = admin.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved_key.status, StatusCode::OK, "{saved_key:?}");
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
    let channels_path = format!("/v1/orgs/{org}/channels");

    let before_key = test.by(&omar).get(&channels_path);
    assert_eq!(before_key.status, StatusCode::CONFLICT, "{before_key:?}");
    assert!(
        text(&before_key.body["error"]).contains("Publora key"),
        "{before_key:?}"
    );

    let channels_key = "key-channels";
    save_key(&test.by(&jane), &org, channels_key);
    let listed_channels = test.by(&omar).get(&channels_path);
    assert_eq!(
        listed_channels.status,
        StatusCode::OK,
        "{listed_channels:?}"
    );
    assert_eq!(
        listed_channels.body["channels"],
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

    // Once as the key was saved, its accounts read (src/socials.rs), then once each listing.
    assert_eq!(test.by(&jane).get(&channels_path).status, StatusCode::OK);
    let requests_sent: Vec<String> = test
        .api
        .publora
        .sent_with(channels_key)
        .iter()
        .map(|sent| format!("{} {}", sent.method, sent.path))
        .collect();
    assert_eq!(
        requests_sent,
        [
            "GET platform-connections",
            "GET platform-connections",
            "GET platform-connections"
        ]
    );

    assert_eq!(
        test.by(&lina).get(&channels_path).status,
        StatusCode::NOT_FOUND
    );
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
    let owner_path = |channel: &str| format!("/v1/orgs/{org}/channels/{channel}/owner");
    let omar_owner = json!({ "owner": { "kind": "member", "memberId": omar.id } });

    // Omar takes LinkedIn as his own; the listing says so.
    let taken_by_omar = test
        .by(&omar)
        .put(&owner_path("linkedin-jane"), omar_owner.clone());
    assert_eq!(taken_by_omar.status, StatusCode::OK, "{taken_by_omar:?}");
    assert_eq!(taken_by_omar.body["owner"], omar_owner["owner"]);
    let listed_channels = test.by(&jane).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(
        listed_channels.body["channels"][0]["owner"],
        omar_owner["owner"]
    );
    assert_eq!(listed_channels.body["channels"][1]["owner"], json!(null));

    // He gives nothing to the org, nor takes what is the org's; Jane, an admin, does.
    let org_owner = json!({ "owner": { "kind": "org" } });
    let refused_to_omar = test
        .by(&omar)
        .put(&owner_path("twitter-jane"), org_owner.clone());
    assert_eq!(
        refused_to_omar.status,
        StatusCode::FORBIDDEN,
        "{refused_to_omar:?}"
    );
    let given_to_org = test
        .by(&jane)
        .put(&owner_path("twitter-jane"), org_owner.clone());
    assert_eq!(given_to_org.body["owner"], org_owner["owner"]);
    let taken_from_org = test
        .by(&omar)
        .put(&owner_path("twitter-jane"), omar_owner.clone());
    assert_eq!(
        taken_from_org.status,
        StatusCode::FORBIDDEN,
        "{taken_from_org:?}"
    );

    // Not to someone outside the org; not on a channel Publora hasn't.
    let lina_owner = json!({ "owner": { "kind": "member", "memberId": lina.id } });
    let given_to_lina = test.by(&jane).put(&owner_path("linkedin-jane"), lina_owner);
    assert_eq!(
        given_to_lina.status,
        StatusCode::BAD_REQUEST,
        "{given_to_lina:?}"
    );
    let unknown_channel = test.by(&jane).put(&owner_path("linkedin-gone"), org_owner);
    assert_eq!(
        unknown_channel.status,
        StatusCode::NOT_FOUND,
        "{unknown_channel:?}"
    );

    // Omar lets his go: nobody's again.
    let let_go = test
        .by(&omar)
        .put(&owner_path("linkedin-jane"), json!({ "owner": null }));
    assert_eq!(let_go.body["owner"], json!(null));
    assert_eq!(
        test.by(&lina)
            .put(&owner_path("linkedin-jane"), json!({ "owner": null }))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// When Publora refuses the org's key, the listing says so, in words to act on.
fn says_why_publora_refuses(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    save_key(&test.by(&jane), &org, "refuse-401");

    let refused_listing = test.by(&jane).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(
        refused_listing.status,
        StatusCode::BAD_GATEWAY,
        "{refused_listing:?}"
    );
    assert!(
        text(&refused_listing.body["error"]).contains("rejected the API key"),
        "{refused_listing:?}"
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
    let settings_path = format!("/v1/orgs/{org}/settings");
    let mock_change = |on: bool| json!({ "mockPublora": on });

    assert_eq!(
        test.by(&omar).put(&settings_path, mock_change(true)).status,
        StatusCode::FORBIDDEN
    );
    let mock_on = test.by(&jane).put(&settings_path, mock_change(true));
    assert_eq!(mock_on.status, StatusCode::OK, "{mock_on:?}");
    assert_eq!(mock_on.body["mockPublora"], true);

    let listed_channels = test.by(&omar).get(&format!("/v1/orgs/{org}/channels"));
    assert_eq!(
        listed_channels.status,
        StatusCode::OK,
        "{listed_channels:?}"
    );
    let channel_ids: Vec<String> = listed_channels.body["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|channel| text(&channel["platformId"]))
        .collect();
    assert_eq!(
        channel_ids,
        [
            "linkedin-mock-jane",
            "linkedin-mock-acme",
            "twitter-mock-jane",
            "bluesky-mock-jane"
        ]
    );
    let listed_connections = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/publora/connections"));
    assert_eq!(
        listed_connections.body["connections"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let my_settings_path = format!("/v1/orgs/{org}/me/settings");
    let chosen_connection = test.by(&omar).put(
        &my_settings_path,
        json!({ "publoraPlatform": "linkedin-mock-jane" }),
    );
    assert_eq!(
        chosen_connection.status,
        StatusCode::OK,
        "{chosen_connection:?}"
    );
    assert_eq!(
        test.by(&jane)
            .put(&settings_path, mock_change(false))
            .status,
        StatusCode::OK
    );
    assert_eq!(
        test.by(&omar).get(&my_settings_path).body["publoraPlatform"],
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
