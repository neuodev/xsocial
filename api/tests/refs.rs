//! The ref routes (src/refs.rs), called over HTTP on the real build (packages/testing): the posts
//! the org's members save as references, saved again as pages show them, noted and removed.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Test, text};

/// A post as Recruitera's posts page shows it, `urn` its URN.
fn post(urn: &str) -> Value {
    json!({
        "urn": urn,
        "url": format!("https://www.linkedin.com/feed/update/{urn}/"),
        "author": { "name": " Recruitera\n", "url": "https://www.linkedin.com/company/recruitera-ai/posts",
                    "pictureUrl": null, "headline": "5,818 followers" },
        "context": "  ",
        "text": "So, have you checked us out yet?",
        "media": [{ "kind": "image", "url": "https://media.licdn.com/i", "alt": null }],
        "counts": { "reactions": 6, "comments": null, "reposts": 1 },
        "posted": { "at": 1_792_071_206_994_i64, "precision": 86_400_000 },
        "pageUrl": "https://www.linkedin.com/company/recruitera-ai/posts/",
    })
}

/// A member saves a post as a ref; saved again as a page shows it later, it is brought up to
/// date, keeping what the page no longer shows; another member finds it among a page's posts,
/// notes it, and removes it.
fn saves_notes_and_removes_a_ref(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    const FIRST: &str = "urn:li:activity:7517177661505503232";
    const SECOND: &str = "urn:li:ugcPost:7515394705287716864";

    let saved = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/refs"), post(FIRST));
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["author"]["name"], "Recruitera");
    assert_eq!(saved.body["context"], Value::Null);
    assert_eq!(saved.body["savedBy"], json!(jane.id));
    let id = text(&saved.body["id"]);

    // Omar's page shows it later: more reactions, no media drawn yet.
    let mut later = post(FIRST);
    later["counts"] = json!({ "reactions": 9, "comments": 2, "reposts": null });
    later["media"] = json!([]);
    let again = test.by(&omar).post(&format!("/v1/orgs/{org}/refs"), later);
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["id"], json!(id));
    assert_eq!(
        again.body["counts"],
        json!({ "reactions": 9, "comments": 2, "reposts": 1 })
    );
    assert_eq!(again.body["media"].as_array().unwrap().len(), 1);
    assert_eq!(again.body["savedBy"], json!(jane.id));
    assert_eq!(
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/refs"), post(SECOND))
            .status,
        StatusCode::OK
    );

    let among = test.by(&omar).post(
        &format!("/v1/orgs/{org}/refs/among"),
        json!({ "urns": [SECOND, "urn:li:activity:1", FIRST] }),
    );
    let urns: Vec<String> = among.body["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|saved| text(&saved["urn"]))
        .collect();
    assert_eq!(urns, [SECOND, FIRST]);

    let note = |note: Value| {
        test.by(&omar).put(
            &format!("/v1/orgs/{org}/refs/{id}/note"),
            json!({ "note": note }),
        )
    };
    assert_eq!(
        note(json!(" Open with a question. ")).body["note"],
        "Open with a question."
    );
    assert_eq!(note(json!("  ")).body["note"], Value::Null);
    assert_eq!(
        note(json!("a".repeat(2001))).status,
        StatusCode::BAD_REQUEST
    );

    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/refs"));
    assert_eq!(listed.body["refs"].as_array().unwrap().len(), 2);
    let path = format!("/v1/orgs/{org}/refs/{id}");
    assert_eq!(test.by(&omar).delete(&path).status, StatusCode::NO_CONTENT);
    assert_eq!(test.by(&omar).delete(&path).status, StatusCode::NOT_FOUND);
}

/// A URN that is no post's, or a time with no precision, saves nothing. Outside the org, its
/// refs don't exist.
fn refuses_what_is_no_post(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let mut unrounded = post("urn:li:activity:1");
    unrounded["posted"]["precision"] = json!(0);

    for refused in [
        post("urn:li:inAppPromotion:16342"),
        post("7517177661505503232"),
        unrounded,
    ] {
        let answer = test
            .by(&jane)
            .post(&format!("/v1/orgs/{org}/refs"), refused);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{answer:?}");
    }
    assert!(
        test.by(&jane).get(&format!("/v1/orgs/{org}/refs")).body["refs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        test.by(&lina).get(&format!("/v1/orgs/{org}/refs")).status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        8,
        &tests![saves_notes_and_removes_a_ref, refuses_what_is_no_post],
    );
}
