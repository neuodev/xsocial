//! Annotations on a pull request's lines (src/annotations.rs), over HTTP on the real build
//! (packages/testing): made by any member, on lines highlighted with a comment or without, read
//! all at once with their replies; edited by their maker only, resolved and opened again by any
//! member, removed by their maker or an admin with their replies; refused out of bounds; gone with
//! their repository; and hidden from outside the org. No GitHub is asked: they stay in Xsocial.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test, text};

/// Jane's org, Acme, with Omar a member of it and its repository acme/app by id.
struct Acme {
    jane: Person,
    omar: Person,
    org: String,
    app: String,
}

fn acme(test: &Test) -> Acme {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/repositories"),
        json!({ "repository": "acme/app", "description": "The app" }),
    );
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    let app = text(&added.body["id"]);
    Acme {
        jane,
        omar,
        org,
        app,
    }
}

/// Where acme/app#118's annotations are.
fn pull(acme: &Acme) -> String {
    format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/annotations",
        acme.org, acme.app
    )
}

/// Annotates lines 40 to 42 after the change of api/src/lib.rs, at 9f3c1d2, by `by`, its comment
/// `body`; the annotation.
fn annotate(test: &Test, acme: &Acme, by: &Person, body: Value) -> Value {
    let made = test.by(by).post(
        &pull(acme),
        json!({ "path": "api/src/lib.rs", "side": "head", "startLine": 40, "endLine": 42,
                "commit": "9f3c1d2", "body": body }),
    );
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
    made.body
}

/// The PR's annotations, read by `by`.
fn annotations(test: &Test, acme: &Acme, by: &Person) -> Vec<Value> {
    let read = test.by(by).get(&pull(acme));
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    read.body["annotations"].as_array().cloned().unwrap()
}

/// A member highlights lines with a comment, another with none; any member reads both, oldest
/// first, with who made them, on which lines and at which commit.
fn annotates_lines_with_a_comment_or_without(test: &Test) {
    let acme = acme(test);

    let commented = annotate(test, &acme, &acme.omar, json!(" Why twice? "));
    let highlighted = annotate(test, &acme, &acme.jane, Value::Null);

    assert_eq!(commented["body"], "Why twice?", "trimmed");
    assert_eq!(commented["createdBy"], json!(acme.omar.id));
    assert_eq!(
        (commented["startLine"].clone(), commented["endLine"].clone()),
        (json!(40), json!(42))
    );
    assert_eq!(
        (commented["side"].clone(), commented["commit"].clone()),
        (json!("head"), json!("9f3c1d2"))
    );
    assert_eq!(commented["replies"], json!([]));
    assert_eq!(highlighted["body"], Value::Null);
    let read = annotations(test, &acme, &acme.jane);
    let ids: Vec<&Value> = read.iter().map(|annotation| &annotation["id"]).collect();
    assert_eq!(ids, [&commented["id"], &highlighted["id"]]);
}

/// Replies follow their annotation, oldest first, in its thread; a reply is edited by its writer
/// alone and removed by its writer or an admin.
fn replies_under_an_annotation_in_its_thread(test: &Test) {
    let acme = acme(test);
    let annotation = annotate(test, &acme, &acme.omar, json!("Why twice?"));
    let replies = format!(
        "/v1/orgs/{}/annotations/{}/replies",
        acme.org,
        text(&annotation["id"])
    );

    let first = test
        .by(&acme.jane)
        .post(&replies, json!({ "body": "Fixed." }));
    let second = test
        .by(&acme.omar)
        .post(&replies, json!({ "body": "Thanks" }));
    assert_eq!(first.status, StatusCode::CREATED, "{first:?}");
    assert_eq!(second.status, StatusCode::CREATED, "{second:?}");
    let read = annotations(test, &acme, &acme.omar);
    let bodies: Vec<&Value> = read[0]["replies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|reply| &reply["body"])
        .collect();
    assert_eq!(bodies, ["Fixed.", "Thanks"]);

    // Its writer edits it; anyone else is refused.
    let reply = format!(
        "/v1/orgs/{}/annotation-replies/{}",
        acme.org,
        text(&first.body["id"])
    );
    let edited = test
        .by(&acme.jane)
        .put(&reply, json!({ "body": "Fixed in 9f3c1d2." }));
    assert_eq!(edited.status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited.body["body"], "Fixed in 9f3c1d2.");
    let theirs = test.by(&acme.omar).put(&reply, json!({ "body": "No" }));
    assert_eq!(theirs.status, StatusCode::FORBIDDEN, "{theirs:?}");

    // Omar, a member, can't remove Jane's reply; Jane, an admin, removes Omar's.
    assert_eq!(
        test.by(&acme.omar).delete(&reply).status,
        StatusCode::FORBIDDEN
    );
    let omars = format!(
        "/v1/orgs/{}/annotation-replies/{}",
        acme.org,
        text(&second.body["id"])
    );
    assert_eq!(
        test.by(&acme.jane).delete(&omars).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        annotations(test, &acme, &acme.omar)[0]["replies"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

/// Its maker edits an annotation's comment, or takes it away to only highlight; anyone else is
/// refused.
fn edits_an_annotations_comment_by_its_maker_alone(test: &Test) {
    let acme = acme(test);
    let annotation = annotate(test, &acme, &acme.omar, Value::Null);
    let one = format!(
        "/v1/orgs/{}/annotations/{}",
        acme.org,
        text(&annotation["id"])
    );

    let commented = test
        .by(&acme.omar)
        .put(&one, json!({ "body": "Why twice?" }));
    assert_eq!(commented.status, StatusCode::OK, "{commented:?}");
    assert_eq!(commented.body["body"], "Why twice?");
    let cleared = test.by(&acme.omar).put(&one, json!({ "body": null }));
    assert_eq!(cleared.body["body"], Value::Null);

    let theirs = test.by(&acme.jane).put(&one, json!({ "body": "Mine now" }));
    assert_eq!(theirs.status, StatusCode::FORBIDDEN, "{theirs:?}");
}

/// Any member resolves an annotation, and opens it again; resolving one resolved keeps who
/// resolved it first.
fn resolves_an_annotation_and_opens_it_again(test: &Test) {
    let acme = acme(test);
    let annotation = annotate(test, &acme, &acme.jane, json!("Why twice?"));
    let resolved = format!(
        "/v1/orgs/{}/annotations/{}/resolved",
        acme.org,
        text(&annotation["id"])
    );

    let done = test
        .by(&acme.omar)
        .put(&resolved, json!({ "resolved": true }));
    assert_eq!(done.status, StatusCode::OK, "{done:?}");
    assert_eq!(done.body["resolvedBy"], json!(acme.omar.id));
    assert!(done.body["resolvedAt"].is_number());
    let again = test
        .by(&acme.jane)
        .put(&resolved, json!({ "resolved": true }));
    assert_eq!(again.body["resolvedBy"], json!(acme.omar.id), "first kept");

    let opened = test
        .by(&acme.jane)
        .put(&resolved, json!({ "resolved": false }));
    assert_eq!(opened.status, StatusCode::OK, "{opened:?}");
    assert_eq!(
        (
            opened.body["resolvedBy"].clone(),
            opened.body["resolvedAt"].clone()
        ),
        (Value::Null, Value::Null)
    );
}

/// Its maker or an admin removes an annotation, its replies with it; any other member is refused.
fn removes_an_annotation_by_its_maker_or_an_admin(test: &Test) {
    let acme = acme(test);
    let janes = annotate(test, &acme, &acme.jane, json!("Why twice?"));
    let omars = annotate(test, &acme, &acme.omar, Value::Null);
    let one = |annotation: &Value| {
        format!(
            "/v1/orgs/{}/annotations/{}",
            acme.org,
            text(&annotation["id"])
        )
    };
    let replied = test.by(&acme.omar).post(
        &format!("{}/replies", one(&janes)),
        json!({ "body": "Fixed." }),
    );
    assert_eq!(replied.status, StatusCode::CREATED, "{replied:?}");

    assert_eq!(
        test.by(&acme.omar).delete(&one(&janes)).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&acme.omar).delete(&one(&omars)).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&acme.jane).delete(&one(&janes)).status,
        StatusCode::NO_CONTENT
    );
    assert!(annotations(test, &acme, &acme.jane).is_empty());

    // Its reply went with it.
    let reply = format!(
        "/v1/orgs/{}/annotation-replies/{}",
        acme.org,
        text(&replied.body["id"])
    );
    assert_eq!(
        test.by(&acme.omar).delete(&reply).status,
        StatusCode::NOT_FOUND
    );
}

/// A path, lines, side, commit or comment out of bounds is refused, as is no such repository.
fn refuses_an_annotation_out_of_bounds(test: &Test) {
    let acme = acme(test);
    let made = |change: Value| {
        let mut body = json!({ "path": "api/src/lib.rs", "side": "head", "startLine": 40,
                               "endLine": 42, "commit": "9f3c1d2", "body": null });
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }
        test.by(&acme.omar).post(&pull(&acme), body)
    };

    for change in [
        json!({ "path": "" }),
        json!({ "startLine": 0 }),
        json!({ "startLine": 43 }),
        json!({ "endLine": 1040 }),
        json!({ "commit": "main" }),
        json!({ "body": "  " }),
    ] {
        let answer = made(change.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{change}: {answer:?}"
        );
    }
    let side = made(json!({ "side": "left" }));
    assert!(side.status.is_client_error(), "{side:?}");

    let elsewhere = test.by(&acme.omar).get(&format!(
        "/v1/orgs/{}/repositories/nope/pulls/118/annotations",
        acme.org
    ));
    assert_eq!(elsewhere.status, StatusCode::NOT_FOUND, "{elsewhere:?}");
}

/// Removing the repository takes its annotations with it.
fn removes_the_annotations_with_their_repository(test: &Test) {
    let acme = acme(test);
    let annotation = annotate(test, &acme, &acme.omar, json!("Why twice?"));

    let removed = test
        .by(&acme.jane)
        .delete(&format!("/v1/orgs/{}/repositories/{}", acme.org, acme.app));
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");

    let resolved = test.by(&acme.jane).put(
        &format!(
            "/v1/orgs/{}/annotations/{}/resolved",
            acme.org,
            text(&annotation["id"])
        ),
        json!({ "resolved": true }),
    );
    assert_eq!(resolved.status, StatusCode::NOT_FOUND, "{resolved:?}");
}

/// Someone outside the org reads, makes, changes and replies to none of its annotations.
fn hides_the_annotations_from_outside_the_org(test: &Test) {
    let acme = acme(test);
    let annotation = annotate(test, &acme, &acme.omar, json!("Why twice?"));
    let one = format!(
        "/v1/orgs/{}/annotations/{}",
        acme.org,
        text(&annotation["id"])
    );
    let reply = test
        .by(&acme.omar)
        .post(&format!("{one}/replies"), json!({ "body": "Fixed." }));
    let reply = format!(
        "/v1/orgs/{}/annotation-replies/{}",
        acme.org,
        text(&reply.body["id"])
    );
    let lina = test.person("lina");

    for answer in [
        test.by(&lina).get(&pull(&acme)),
        test.by(&lina).post(
            &pull(&acme),
            json!({ "path": "a.rs", "side": "head", "startLine": 1, "endLine": 1,
                    "commit": "9f3c1d2", "body": null }),
        ),
        test.by(&lina).put(&one, json!({ "body": "x" })),
        test.by(&lina)
            .put(&format!("{one}/resolved"), json!({ "resolved": true })),
        test.by(&lina).delete(&one),
        test.by(&lina)
            .post(&format!("{one}/replies"), json!({ "body": "x" })),
        test.by(&lina).put(&reply, json!({ "body": "x" })),
        test.by(&lina).delete(&reply),
    ] {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

fn main() {
    support::people::run(
        33,
        &tests![
            annotates_lines_with_a_comment_or_without,
            replies_under_an_annotation_in_its_thread,
            edits_an_annotations_comment_by_its_maker_alone,
            resolves_an_annotation_and_opens_it_again,
            removes_an_annotation_by_its_maker_or_an_admin,
            refuses_an_annotation_out_of_bounds,
            removes_the_annotations_with_their_repository,
            hides_the_annotations_from_outside_the_org,
        ],
    );
}
