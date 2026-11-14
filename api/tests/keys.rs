//! The Publora keys routes (src/keys.rs), called over HTTP on the real build (packages/testing):
//! the org's keys, which its admins bring, rename, replace, publish through and remove, and every
//! member lists; and the old `/secrets/publora-key` route, which desktops from before keys still
//! call, on the publishing key.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test};

/// Jane, admin of her org, and Omar, a member of it.
fn jane_and_omar(test: &Test) -> (Person, Person, String) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (jane, omar, org)
}

/// An admin brings keys, the first one publishing; the same key may come twice, under another
/// name, told which it is the same as; a member lists them, only as hints, and brings none.
fn brings_the_orgs_keys_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let keys_path = format!("/v1/orgs/{org}/publora/keys");

    assert_eq!(test.by(&omar).get(&keys_path).body, json!({ "keys": [] }));
    let omar_adding = test
        .by(&omar)
        .post(&keys_path, json!({ "name": "Mine", "key": "sk_pub_omar" }));
    assert_eq!(omar_adding.status, StatusCode::FORBIDDEN, "{omar_adding:?}");

    let agency_added = test.by(&jane).post(
        &keys_path,
        json!({ "name": " Agency ", "key": " sk_pub_agency_1 " }),
    );
    assert_eq!(agency_added.status, StatusCode::CREATED, "{agency_added:?}");
    assert_eq!(agency_added.body["key"]["name"], "Agency", "trimmed");
    assert_eq!(
        agency_added.body["key"]["publishes"], true,
        "the org's first"
    );
    assert_eq!(agency_added.body["sameAs"], json!([]));
    assert!(
        !agency_added.body.to_string().contains("sk_pub_agency_1"),
        "never the key itself"
    );

    let name_taken = test.by(&jane).post(
        &keys_path,
        json!({ "name": "agency", "key": "sk_pub_other" }),
    );
    assert_eq!(
        name_taken.status,
        StatusCode::CONFLICT,
        "a name once, whatever its case"
    );
    let agency_again = test.by(&jane).post(
        &keys_path,
        json!({ "name": "Agency 2", "key": "sk_pub_agency_1" }),
    );
    assert_eq!(agency_again.status, StatusCode::CREATED, "{agency_again:?}");
    assert_eq!(agency_again.body["key"]["publishes"], false);
    assert_eq!(
        agency_again.body["sameAs"],
        json!([agency_added.body["key"]])
    );

    let listed_keys = test.by(&omar).get(&keys_path);
    assert_eq!(
        listed_keys.body["keys"],
        json!([agency_added.body["key"], agency_again.body["key"]]),
        "in the order they were brought"
    );

    for refused_key in [
        json!({ "name": "  ", "key": "sk_pub_3" }),
        json!({ "name": "a".repeat(101), "key": "sk_pub_3" }),
        json!({ "name": "Third", "key": "" }),
        json!({ "name": "Third", "key": "k".repeat(501) }),
    ] {
        let refusal = test.by(&jane).post(&keys_path, refused_key.clone());
        assert_eq!(refusal.status, StatusCode::BAD_REQUEST, "{refused_key}");
    }
}

/// An admin renames a key, replaces its value and moves publishing to another key, which the old
/// settings route shows; a member changes none; a key of another org is not found.
fn changes_the_orgs_keys_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let keys_path = format!("/v1/orgs/{org}/publora/keys");
    let acme_key = test
        .by(&jane)
        .post(&keys_path, json!({ "name": "Acme", "key": "sk_pub_acme" }))
        .body["key"]
        .clone();
    let agency_key = test
        .by(&jane)
        .post(
            &keys_path,
            json!({ "name": "Agency", "key": "sk_pub_agency" }),
        )
        .body["key"]
        .clone();
    let key_path = |key: &Value| format!("{keys_path}/{}", key["id"].as_str().unwrap());

    let renamed_key = test
        .by(&jane)
        .put(&key_path(&agency_key), json!({ "name": "Agency EU" }));
    assert_eq!(renamed_key.status, StatusCode::OK, "{renamed_key:?}");
    assert_eq!(renamed_key.body["name"], "Agency EU");
    let name_taken = test
        .by(&jane)
        .put(&key_path(&agency_key), json!({ "name": "ACME" }));
    assert_eq!(name_taken.status, StatusCode::CONFLICT);
    assert_eq!(
        test.by(&omar)
            .put(&key_path(&agency_key), json!({ "name": "Mine" }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&jane)
            .put(&key_path(&acme_key), json!({ "publishes": false }))
            .status,
        StatusCode::BAD_REQUEST,
        "publishing moves to another key, never to none"
    );

    // Omar's identity is one of the org's accounts, whichever key reaches it: moving publishing
    // keeps it.
    let my_settings_path = format!("/v1/orgs/{org}/me/settings");
    test.by(&omar).put(
        &my_settings_path,
        json!({ "publoraPlatform": "linkedin-Tz9W5i6ZYG" }),
    );
    let now_publishing = test
        .by(&jane)
        .put(&key_path(&agency_key), json!({ "publishes": true }));
    assert_eq!(now_publishing.body["publishes"], true, "{now_publishing:?}");
    let listed_keys = test.by(&jane).get(&keys_path).body["keys"].clone();
    assert_eq!(listed_keys[0]["publishes"], false, "Acme no longer");
    assert_eq!(
        test.by(&omar).get(&my_settings_path).body["publoraPlatform"],
        "linkedin-Tz9W5i6ZYG"
    );

    let replaced_key = test.by(&jane).put(
        &key_path(&agency_key),
        json!({ "key": "sk_pub_agency_new_value" }),
    );
    assert_eq!(replaced_key.status, StatusCode::OK, "{replaced_key:?}");
    assert_ne!(replaced_key.body["hint"], agency_key["hint"]);
    let org_settings = test.by(&omar).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(
        org_settings.body["secrets"]["publoraKey"], replaced_key.body["hint"],
        "the old route's hint is the publishing key's"
    );

    // Omar's own org sees none of Acme's keys.
    let omar_org = test.by(&omar).org("Omar Co");
    let agency_in_omar_org = format!(
        "/v1/orgs/{omar_org}/publora/keys/{}",
        agency_key["id"].as_str().unwrap()
    );
    assert_eq!(
        test.by(&omar)
            .put(&agency_in_omar_org, json!({ "name": "Mine" }))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// An admin removes a key, the publishing one too, leaving the org publishing through none;
/// the old secrets route brings the org's first key, "Publora", replaces its value, and removes
/// it.
fn removes_the_orgs_keys_and_keeps_the_old_route(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let keys_path = format!("/v1/orgs/{org}/publora/keys");
    let secret_path = format!("/v1/orgs/{org}/secrets/publora-key");

    let first_saved = test
        .by(&jane)
        .put(&secret_path, json!({ "value": "sk_pub_first" }));
    assert_eq!(first_saved.status, StatusCode::OK, "{first_saved:?}");
    let listed_keys = test.by(&jane).get(&keys_path).body["keys"].clone();
    assert_eq!(listed_keys.as_array().map(Vec::len), Some(1));
    assert_eq!(listed_keys[0]["name"], "Publora");
    assert_eq!(listed_keys[0]["publishes"], true);
    assert_eq!(listed_keys[0]["hint"], first_saved.body["hint"]);

    let second_saved = test
        .by(&jane)
        .put(&secret_path, json!({ "value": "sk_pub_second_value" }));
    let keys_after_second = test.by(&jane).get(&keys_path).body["keys"].clone();
    assert_eq!(
        keys_after_second.as_array().map(Vec::len),
        Some(1),
        "replaced, not added"
    );
    assert_eq!(keys_after_second[0]["hint"], second_saved.body["hint"]);
    assert_eq!(
        test.by(&omar).get(&secret_path).status,
        StatusCode::FORBIDDEN,
        "it never leaves the API"
    );

    let key_path = format!(
        "{keys_path}/{}",
        keys_after_second[0]["id"].as_str().unwrap()
    );
    assert_eq!(
        test.by(&omar).delete(&key_path).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&jane).delete(&key_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(test.by(&jane).get(&keys_path).body, json!({ "keys": [] }));
    assert_eq!(
        test.by(&jane).delete(&key_path).status,
        StatusCode::NOT_FOUND,
        "gone"
    );

    test.by(&jane)
        .put(&secret_path, json!({ "value": "sk_pub_third" }));
    assert_eq!(
        test.by(&jane).delete(&secret_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(test.by(&jane).get(&keys_path).body, json!({ "keys": [] }));
    let org_settings = test.by(&omar).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(org_settings.body["secrets"]["publoraKey"], Value::Null);
}

fn main() {
    support::people::run(
        34,
        &tests![
            brings_the_orgs_keys_by_its_admins,
            changes_the_orgs_keys_by_its_admins,
            removes_the_orgs_keys_and_keeps_the_old_route,
        ],
    );
}
