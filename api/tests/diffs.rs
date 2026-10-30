//! A pull request's diffs (src/diffs/), over HTTP on the real build (packages/testing): started
//! by any member, with the PR's files as GitHub lists them kept and the repository's layers
//! copied; a new one superseding the one under way; read whole and by their files; refused for a
//! PR GitHub doesn't have; and gone with their repository. GitHub is a stand-in here answering as
//! its REST API would (packages/testing/src/github.rs, `answer`).
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test, text};

/// Jane's org, Acme, with Omar a member of it, its GitHub token (one of its own, so the stand-in's
/// answers are its alone), its repository acme/app by id, with two layers, and GitHub answering
/// for acme/app#118: its head and base, and its three files on one page.
struct Acme {
    jane: Person,
    omar: Person,
    org: String,
    token: String,
    app: String,
}

fn acme(test: &Test) -> Acme {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);

    // The token, the repository and its layers, as an admin sets them in Settings.
    let token = format!("github_pat_{org}");
    let set = test.by(&jane).put(
        &format!("/v1/orgs/{org}/secrets/github-token"),
        json!({ "value": token }),
    );
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/repositories"),
        json!({ "repository": "acme/app", "description": "The app" }),
    );
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    let app = text(&added.body["id"]);
    let layers = test.by(&jane).put(
        &format!("/v1/orgs/{org}/repositories/{app}/layers"),
        json!({ "layers": [
            { "name": "Schema", "description": "SQL migrations" },
            { "name": "UI", "description": "React" },
        ] }),
    );
    assert_eq!(layers.status, StatusCode::OK, "{layers:?}");

    // GitHub's acme/app#118: at 9f3c1d2 into 1d5fe91, three files, one a test.
    test.api.github.answer(
        &token,
        "GET /repos/acme/app/pulls/118",
        json!({ "number": 118, "head": { "sha": "9f3c1d2" }, "base": { "sha": "1d5fe91" } }),
    );
    test.api.github.answer(
        &token,
        "GET /repos/acme/app/pulls/118/files?per_page=100&page=1",
        json!([
            { "filename": "api/migrations/0047_diffs.sql", "status": "added", "additions": 40,
              "deletions": 0, "patch": "@@ -0,0 +1,2 @@\n+CREATE TABLE diffs (\n+);" },
            { "filename": "desktop/src/page.tsx", "status": "modified", "additions": 3,
              "deletions": 1, "patch": "@@ -1 +1 @@\n-a\n+b" },
            { "filename": "api/tests/diffs.rs", "status": "added", "additions": 9, "deletions": 0 },
        ]),
    );

    Acme {
        jane,
        omar,
        org,
        token,
        app,
    }
}

/// Starts a diff of acme/app#118, by `by`; the diff.
fn start(test: &Test, acme: &Acme, by: &Person) -> Value {
    let path = format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/diffs",
        acme.org, acme.app
    );
    let started = test.by(by).post(&path, json!({}));
    assert_eq!(started.status, StatusCode::CREATED, "{started:?}");
    started.body
}

/// A member starts a diff of a PR: waiting for their desktop, at the PR's head, the repository's
/// layers copied, its files kept as GitHub listed them, read whole by any member.
fn starts_a_diff_with_its_files_kept_and_its_layers_copied(test: &Test) {
    let acme = acme(test);

    let diff = start(test, &acme, &acme.omar);

    assert_eq!(diff["status"], "waiting");
    assert_eq!(diff["startedBy"], json!(acme.omar.id));
    assert_eq!(
        (diff["number"].clone(), diff["headSha"].clone()),
        (json!(118), json!("9f3c1d2"))
    );
    assert_eq!(diff["baseSha"], "1d5fe91");
    assert_eq!(
        (diff["files"].clone(), diff["truncated"].clone()),
        (json!(3), json!(false))
    );
    assert_eq!(diff["groups"], Value::Null);
    assert_eq!(diff["attempts"], 0);
    let names: Vec<&str> = diff["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| layer["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Schema", "UI"], "the layers copied, in their order");

    let id = text(&diff["id"]);
    let read = test
        .by(&acme.jane)
        .get(&format!("/v1/orgs/{}/diffs/{id}", acme.org));
    assert_eq!(read.body, diff);
    let files = test
        .by(&acme.jane)
        .get(&format!("/v1/orgs/{}/diffs/{id}/files", acme.org));
    assert_eq!(files.status, StatusCode::OK, "{files:?}");
    assert_eq!(files.body["truncated"], false);
    assert_eq!(
        files.body["files"][0]["path"],
        "api/migrations/0047_diffs.sql"
    );
    assert_eq!(files.body["files"][1]["patch"], "@@ -1 +1 @@\n-a\n+b");
    assert_eq!(
        files.body["files"][2]["patch"],
        Value::Null,
        "listed without one"
    );

    // Its layers changed later leave it as it was.
    let layers = format!("/v1/orgs/{}/repositories/{}/layers", acme.org, acme.app);
    let only = json!({ "layers": [ { "name": "Web", "description": "All of it" } ] });
    assert_eq!(
        test.by(&acme.jane).put(&layers, only).status,
        StatusCode::OK
    );
    let again = test
        .by(&acme.omar)
        .get(&format!("/v1/orgs/{}/diffs/{id}", acme.org));
    assert_eq!(again.body["layers"], diff["layers"]);
}

/// Another member starting over supersedes the diff under way, which names the new one; the PR's
/// diffs list the new one first.
fn supersedes_the_diff_under_way_when_a_member_starts_over(test: &Test) {
    let acme = acme(test);
    let first = start(test, &acme, &acme.omar);

    let second = start(test, &acme, &acme.jane);

    let old = test.by(&acme.omar).get(&format!(
        "/v1/orgs/{}/diffs/{}",
        acme.org,
        text(&first["id"])
    ));
    assert_eq!(old.body["status"], "superseded");
    assert_eq!(old.body["supersededBy"], second["id"]);
    assert_eq!(second["status"], "waiting");
    assert_eq!(second["startedBy"], json!(acme.jane.id));
    let listed = test.by(&acme.omar).get(&format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/diffs",
        acme.org, acme.app
    ));
    let ids: Vec<&Value> = listed.body["diffs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|diff| &diff["id"])
        .collect();
    assert_eq!(ids, [&second["id"], &first["id"]], "newest first");
}

/// A diff is refused for a PR GitHub doesn't have, a repository the org doesn't list, a number
/// that isn't one, or while the org has no token; none is started then.
fn refuses_a_diff_it_cannot_start(test: &Test) {
    let acme = acme(test);
    let pulls = format!("/v1/orgs/{}/repositories/{}/pulls", acme.org, acme.app);
    let start_at = |path: &str| test.by(&acme.omar).post(path, json!({}));

    let missing = start_at(&format!("{pulls}/999/diffs"));
    assert_eq!(missing.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        missing.error(),
        "acme/app has no pull request #999 the org's GitHub token can see."
    );
    assert_eq!(
        start_at(&format!("{pulls}/x/diffs")).status,
        StatusCode::NOT_FOUND
    );
    let nowhere = format!("/v1/orgs/{}/repositories/nothing/pulls/118/diffs", acme.org);
    assert_eq!(start_at(&nowhere).status, StatusCode::NOT_FOUND);

    let secret = format!("/v1/orgs/{}/secrets/github-token", acme.org);
    assert_eq!(
        test.by(&acme.jane).delete(&secret).status,
        StatusCode::NO_CONTENT
    );
    let tokenless = start_at(&format!("{pulls}/118/diffs"));
    assert_eq!(tokenless.status, StatusCode::CONFLICT);
    assert_eq!(
        test.api.github.asked_with(&acme.token).len(),
        1,
        "only #999 was asked"
    );
    let listed = test.by(&acme.omar).get(&format!("{pulls}/118/diffs"));
    assert_eq!(listed.body, json!({ "diffs": [] }));
}

/// Removing the repository takes its diffs with it.
fn removes_the_diffs_with_their_repository(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);
    let one = format!("/v1/orgs/{}/diffs/{}", acme.org, text(&diff["id"]));

    let repository = format!("/v1/orgs/{}/repositories/{}", acme.org, acme.app);
    assert_eq!(
        test.by(&acme.jane).delete(&repository).status,
        StatusCode::NO_CONTENT
    );

    assert_eq!(test.by(&acme.omar).get(&one).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&acme.omar).get(&format!("{one}/files")).status,
        StatusCode::NOT_FOUND
    );
}

/// Someone outside the org starts, lists and reads none of its diffs.
fn hides_the_diffs_from_outside_the_org(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);
    let lina = test.person("lina");
    let one = format!("/v1/orgs/{}/diffs/{}", acme.org, text(&diff["id"]));
    let pull = format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/diffs",
        acme.org, acme.app
    );

    for answer in [
        test.by(&lina).post(&pull, json!({})),
        test.by(&lina).get(&pull),
        test.by(&lina).get(&one),
        test.by(&lina).get(&format!("{one}/files")),
    ] {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

fn main() {
    support::people::run(
        32,
        &tests![
            starts_a_diff_with_its_files_kept_and_its_layers_copied,
            supersedes_the_diff_under_way_when_a_member_starts_over,
            refuses_a_diff_it_cannot_start,
            removes_the_diffs_with_their_repository,
            hides_the_diffs_from_outside_the_org,
        ],
    );
}
