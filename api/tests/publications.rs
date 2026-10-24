//! The publication routes (src/publications.rs), over HTTP on the real build (packages/testing),
//! against a stand-in of Publora (packages/testing/src/publora.rs), never Publora: drafts kept in
//! Publora with what it has no place for kept here, the library's files put into them, changed,
//! listed a page at a time and deleted; and the same on the pretend Publora, which the API keeps
//! itself.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), and gives its org a
//! Publora key of its own, so the tests run at once without meeting, and each reads back only
//! what was sent with its key.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

/// Saves `key` as `org`'s Publora key, as its admin `by`.
fn save_key(by: &As<'_>, org: &str, key: &str) {
    let saved = by.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
}

/// Uploads a file of `mime` named `name` to the org's library, as a reference; its id.
fn upload(by: &As<'_>, org: &str, name: &str, mime: &str) -> String {
    let answer = by.upload(
        &format!("/v1/orgs/{org}/assets?name={name}&purpose=content"),
        mime,
        vec![1, 2, 3],
    );
    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    text(&answer.body["id"])
}

/// A member drafts a publication from an idea and a ref, tagged, with a photo of the library,
/// for LinkedIn and X: Publora has it, its file put in by a pre-signed address, and the API knows
/// its idea, ref, tag and which file its medium is. They change its text, channels and first
/// comment, put a PDF in and take it off, and list it; once it went out, it can't be changed.
/// Deleting it deletes it in Publora and forgets it here.
fn drafts_changes_and_deletes_a_publication(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let key = "key-drafts";
    save_key(&test.by(&jane), &org, key);
    let publications = format!("/v1/orgs/{org}/publications");
    let photo = upload(&test.by(&jane), &org, "team.png", "image/png");
    let deck = upload(&test.by(&jane), &org, "deck.pdf", "application/pdf");
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/content-tags"),
        json!({ "name": "Hiring" }),
    );
    let tag = text(&tag.body["id"]);
    let quote = test.by(&jane).post(
        &format!("/v1/orgs/{org}/refs/add"),
        json!({ "texts": [{ "text": "Hire slowly" }] }),
    );
    let quote = text(&quote.body["refs"][0]["id"]);

    // Drafted: in Publora, its photo put in, and what Publora has no place for kept here.
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring is a team sport.", "channels": ["linkedin-jane", "twitter-jane"],
                "firstComment": " The guide: https://acme.com ", "refIds": [quote],
                "tagIds": [tag], "assetIds": [photo] }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let draft = &drafted.body;
    let id = text(&draft["id"]);
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["content"], "Hiring is a team sport.");
    assert_eq!(draft["channels"], json!(["linkedin-jane", "twitter-jane"]));
    assert_eq!(draft["firstComment"], "The guide: https://acme.com");
    assert_eq!(draft["scheduledAt"], Value::Null);
    assert_eq!(draft["refIds"], json!([quote]));
    assert_eq!(draft["tags"][0]["name"], "Hiring");
    assert_eq!(draft["createdBy"], json!(jane.id));
    assert_eq!(draft["media"][0]["assetId"], json!(photo));
    assert_eq!(draft["media"][0]["name"], "team.png");
    assert_eq!(draft["media"][0]["kind"], "image");
    assert_eq!(draft["media"][0]["ready"], true);
    assert_eq!(draft["posts"].as_array().unwrap().len(), 2);
    let asked: Vec<String> = test
        .api
        .publora
        .sent_with(key)
        .iter()
        .map(|sent| format!("{} {}", sent.method, sent.path))
        .collect();
    assert_eq!(
        asked[..4],
        [
            "POST create-post",
            "POST get-upload-url",
            "POST complete-media/m2",
            "GET get-post/g1"
        ]
    );
    let put: Vec<usize> = test
        .api
        .publora
        .sent_with("")
        .iter()
        .filter(|sent| sent.path == "/upload/m2")
        .map(|sent| sent.bytes)
        .collect();
    assert_eq!(put, [3], "the photo's bytes, from R2");

    // Changed: its words, channels and first comment in Publora, a PDF in and out.
    let changed = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Hiring is a team sport, and…", "channels": ["linkedin-jane"],
                "firstComment": "", "tagIds": [] }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["content"], "Hiring is a team sport, and…");
    assert_eq!(changed.body["channels"], json!(["linkedin-jane"]));
    assert_eq!(changed.body["firstComment"], Value::Null);
    assert_eq!(changed.body["tags"], json!([]));
    assert_eq!(changed.body["refIds"], json!([quote]), "left out, kept");
    let with_deck = test.by(&jane).post(
        &format!("{publications}/{id}/media"),
        json!({ "assetId": deck }),
    );
    assert_eq!(with_deck.status, StatusCode::OK, "{with_deck:?}");
    let media = with_deck.body["media"].as_array().unwrap();
    assert_eq!(media.len(), 2);
    assert_eq!(media[1]["kind"], "document");
    let pdf = text(&media[1]["id"]);
    let without = test
        .by(&jane)
        .delete(&format!("{publications}/{id}/media/{pdf}"));
    assert_eq!(without.status, StatusCode::OK, "{without:?}");
    assert_eq!(without.body["media"].as_array().unwrap().len(), 1);

    // Listed, the latest first, with its idea and tags from here.
    let listed = test.by(&jane).get(&publications);
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(listed.body["publications"][0]["id"], json!(id));
    assert_eq!(listed.body["publications"][0]["media"], 1);
    assert_eq!(listed.body["next"], Value::Null);
    let drafts = test.by(&jane).get(&format!("{publications}?status=draft"));
    assert_eq!(drafts.body["publications"].as_array().unwrap().len(), 1);
    let none = test
        .by(&jane)
        .get(&format!("{publications}?status=published"));
    assert_eq!(none.body["publications"], json!([]));

    // Once out, it is as it is.
    test.api.publora.publish(key, &id);
    let late = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Too late" }),
    );
    assert_eq!(late.status, StatusCode::BAD_REQUEST, "{late:?}");
    assert!(
        text(&late.body["error"]).contains("can't be changed"),
        "{late:?}"
    );

    // Deleted there and forgotten here.
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&format!("{publications}/{id}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// What can't be drafted drafts nothing: no text, no channel, a channel on a platform we don't
/// publish to, one given twice, an idea, ref, tag or file not the org's, a file Publora takes none
/// of. Without the org's Publora key, there is nowhere to draft; outside the org, nothing.
fn refuses_what_cant_be_drafted(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let publications = format!("/v1/orgs/{org}/publications");
    let draft = |extra: Value| {
        let mut body = json!({ "content": "Hi", "channels": ["linkedin-jane"] });
        if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
            body.extend(extra.clone());
        }
        body
    };

    let keyless = test.by(&jane).post(&publications, draft(json!({})));
    assert_eq!(keyless.status, StatusCode::CONFLICT, "{keyless:?}");

    let key = "key-refusals";
    save_key(&test.by(&jane), &org, key);
    let notes = upload(&test.by(&jane), &org, "notes.txt", "text/plain");
    for refused in [
        draft(json!({ "content": "   " })),
        draft(json!({ "channels": [] })),
        draft(json!({ "channels": ["myspace-jane"] })),
        draft(json!({ "channels": ["linkedin-jane", "linkedin-jane"] })),
        draft(json!({ "ideaId": "missing" })),
        draft(json!({ "refIds": ["missing"] })),
        draft(json!({ "tagIds": ["missing"] })),
        draft(json!({ "assetIds": ["missing"] })),
        draft(json!({ "assetIds": [notes] })),
        draft(json!({ "scheduledTime": "2026-03-01T14:00:00.000Z" })),
    ] {
        let answer = test.by(&jane).post(&publications, refused.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    assert!(
        test.api.publora.sent_with(key).is_empty(),
        "nothing reached Publora"
    );
    assert_eq!(
        test.by(&lina).get(&publications).status,
        StatusCode::NOT_FOUND
    );
}

/// With the pretend Publora on, drafts are kept by the API as Publora would keep them: drafted,
/// read, changed, given a file, listed and deleted, nothing sent anywhere.
fn keeps_the_pretend_publoras_drafts(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let on = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(on.status, StatusCode::OK, "{on:?}");
    let publications = format!("/v1/orgs/{org}/publications");
    let photo = upload(&test.by(&jane), &org, "team.png", "image/png");

    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring", "channels": ["linkedin-mock-jane"], "assetIds": [photo] }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let id = text(&drafted.body["id"]);
    assert_eq!(drafted.body["status"], "draft");
    assert_eq!(drafted.body["media"][0]["assetId"], json!(photo));

    let changed = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Hiring, again", "firstComment": "More: https://acme.com" }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["content"], "Hiring, again");
    assert_eq!(changed.body["firstComment"], "More: https://acme.com");
    let medium = text(&changed.body["media"][0]["id"]);
    let without = test
        .by(&jane)
        .delete(&format!("{publications}/{id}/media/{medium}"));
    assert_eq!(without.body["media"], json!([]), "{without:?}");

    let listed = test.by(&jane).get(&publications);
    assert_eq!(
        listed.body["publications"][0]["id"],
        json!(id),
        "{listed:?}"
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&publications).body["publications"],
        json!([])
    );
}

fn main() {
    support::people::run(
        19,
        &tests![
            drafts_changes_and_deletes_a_publication,
            refuses_what_cant_be_drafted,
            keeps_the_pretend_publoras_drafts
        ],
    );
}
