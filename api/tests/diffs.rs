//! A pull request's diffs (src/diffs/), over HTTP on the real build (packages/testing): started
//! by any member, with the PR's files as GitHub lists them kept and the repository's layers
//! copied; a new one superseding the one under way; read whole and by their files; refused for a
//! PR GitHub doesn't have; and gone with their repository. Built under a fenced lease by a desktop
//! of its starter: leased to one at a time, held by its heartbeat, answered or failed, and every
//! write of a desktop that lost it refused. GitHub is a stand-in here answering as its REST API
//! would (packages/testing/src/github.rs, `answer`).
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting. A lease running out takes 2 minutes, which a test can't wait for; the
//! statement that takes an expired one over is the same that takes a waiting one, and core's
//! `claimable` and `stuck` say when it may (packages/core/src/diffs.rs).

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

/// A desktop of `by` asks for a diff to build, as `device`: the lease, until when and the diff,
/// or `None` when none waits.
fn lease(test: &Test, acme: &Acme, by: &Person, device: &str) -> Option<Value> {
    let path = format!("/v1/orgs/{}/diffs/lease", acme.org);
    let leased = test.by(by).post(&path, json!({ "device": device }));
    match leased.status {
        StatusCode::OK => Some(leased.body),
        StatusCode::NO_CONTENT => None,
        status => panic!("a lease answered {status}: {leased:?}"),
    }
}

/// The groups placing acme/app#118's two files that aren't tests, in `diff`'s layers: the page in
/// UI, given first, the migration in Schema.
fn groups(diff: &Value) -> Value {
    let id = |index: usize| diff["layers"][index]["id"].clone();
    json!([
        { "layer": id(1), "files": [
            { "path": "desktop/src/page.tsx", "why": "Shows the diff's files." },
        ] },
        { "layer": id(0), "files": [
            { "path": "api/migrations/0047_diffs.sql", "why": "Adds the diffs table." },
        ] },
    ])
}

/// The diff starter's desktop leases it, one desktop at a time: building, on that device, its
/// first attempt; their other desktop finds none, nor does another member's. Its heartbeat holds
/// it longer, under its lease alone.
fn leases_a_diff_to_one_desktop_of_its_starter(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);

    assert_eq!(
        lease(test, &acme, &acme.jane, "Jane's iMac"),
        None,
        "not hers"
    );
    let leased = lease(test, &acme, &acme.omar, "Omar's MacBook").expect("his to build");
    assert_eq!(
        lease(test, &acme, &acme.omar, "Omar's Mac mini"),
        None,
        "held"
    );

    let built = &leased["diff"];
    assert_eq!(built["id"], diff["id"]);
    assert_eq!(built["status"], "building");
    assert_eq!(built["leasedOn"], "Omar's MacBook");
    assert_eq!(built["attempts"], 1);
    assert_eq!(built["leaseUntil"], leased["until"]);
    assert!(built.get("leaseId").is_none(), "the lease is the desktop's");

    let id = text(&diff["id"]);
    let heartbeat = format!("/v1/orgs/{}/diffs/{id}/lease", acme.org);
    let held = test
        .by(&acme.omar)
        .post(&heartbeat, json!({ "lease": leased["lease"] }));
    assert_eq!(held.status, StatusCode::OK, "{held:?}");
    assert!(held.body["until"].as_i64() >= leased["until"].as_i64());
    let other = test
        .by(&acme.omar)
        .post(&heartbeat, json!({ "lease": "not-it" }));
    assert_eq!(other.status, StatusCode::CONFLICT);
    assert_eq!(
        other.error(),
        "Omar's MacBook took this diff over when this lease ran out."
    );
    let jane = test
        .by(&acme.jane)
        .post(&heartbeat, json!({ "lease": leased["lease"] }));
    assert_eq!(jane.status, StatusCode::FORBIDDEN);
}

/// Its desktop answers it: an answer leaving a file out is refused, saying which, for Claude to
/// be asked again; one placing each is kept in the layers' order, the diff built, and the same
/// answer again is refused, its lease gone.
fn builds_a_diff_from_an_answer_checked_and_put_in_order(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);
    let leased = lease(test, &acme, &acme.omar, "Omar's MacBook").expect("his to build");
    let answer = format!("/v1/orgs/{}/diffs/{}/answer", acme.org, text(&diff["id"]));

    let mut short = groups(&diff);
    short[0]["files"] = json!([]);
    let refused = test.by(&acme.omar).post(
        &answer,
        json!({ "lease": leased["lease"], "groups": short }),
    );
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        refused.error(),
        "`desktop/src/page.tsx` is placed in no layer"
    );

    let body = json!({ "lease": leased["lease"], "groups": groups(&diff) });
    let built = test.by(&acme.omar).post(&answer, body.clone());
    assert_eq!(built.status, StatusCode::OK, "{built:?}");
    assert_eq!(built.body["status"], "built");
    let order: Vec<&str> = built.body["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["files"][0]["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        order,
        ["api/migrations/0047_diffs.sql", "desktop/src/page.tsx"],
        "Schema, then UI"
    );
    assert_eq!(
        built.body["groups"][0]["files"][0]["why"],
        "Adds the diffs table."
    );

    let again = test.by(&acme.omar).post(&answer, body);
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.error(), "This diff is built already.");
}

/// A member starting over fences the desktop building the old diff: its heartbeat and answer are
/// refused, saying so, and the old diff's files are gone; the new one is its starter's to build.
fn refuses_a_superseded_build_its_writes(test: &Test) {
    let acme = acme(test);
    let first = start(test, &acme, &acme.omar);
    let leased = lease(test, &acme, &acme.omar, "Omar's MacBook").expect("his to build");

    let second = start(test, &acme, &acme.jane);

    let old = format!("/v1/orgs/{}/diffs/{}", acme.org, text(&first["id"]));
    let heartbeat = test
        .by(&acme.omar)
        .post(&format!("{old}/lease"), json!({ "lease": leased["lease"] }));
    assert_eq!(heartbeat.status, StatusCode::CONFLICT);
    assert!(
        heartbeat.error().starts_with("A member started over"),
        "{heartbeat:?}"
    );
    let answer = json!({ "lease": leased["lease"], "groups": groups(&first) });
    let late = test.by(&acme.omar).post(&format!("{old}/answer"), answer);
    assert_eq!(late.status, StatusCode::CONFLICT);
    assert_eq!(
        test.by(&acme.omar).get(&format!("{old}/files")).status,
        StatusCode::GONE
    );
    assert_eq!(test.by(&acme.omar).get(&old).body["status"], "superseded");

    assert_eq!(lease(test, &acme, &acme.omar, "Omar's MacBook"), None);
    let hers = lease(test, &acme, &acme.jane, "Jane's iMac").expect("hers to build");
    assert_eq!(hers["diff"]["id"], second["id"]);
}

/// Its desktop says why it couldn't build it: the diff failed with that reason, its lease gone;
/// a failure with no reason is refused.
fn fails_a_diff_its_desktop_could_not_build(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);
    let leased = lease(test, &acme, &acme.omar, "Omar's MacBook").expect("his to build");
    let one = format!("/v1/orgs/{}/diffs/{}", acme.org, text(&diff["id"]));

    let blank = test.by(&acme.omar).post(
        &format!("{one}/fail"),
        json!({ "lease": leased["lease"], "error": "  " }),
    );
    assert_eq!(blank.status, StatusCode::BAD_REQUEST);

    let failed = test.by(&acme.omar).post(
        &format!("{one}/fail"),
        json!({ "lease": leased["lease"], "error": "Claude timed out" }),
    );
    assert_eq!(failed.status, StatusCode::OK, "{failed:?}");
    assert_eq!(
        (failed.body["status"].clone(), failed.body["error"].clone()),
        (json!("failed"), json!("Claude timed out"))
    );
    let heartbeat = test
        .by(&acme.omar)
        .post(&format!("{one}/lease"), json!({ "lease": leased["lease"] }));
    assert_eq!(heartbeat.status, StatusCode::CONFLICT);
    assert_eq!(
        heartbeat.error(),
        "This diff failed already: Claude timed out"
    );
    assert_eq!(lease(test, &acme, &acme.omar, "Omar's MacBook"), None);
}

/// A member marks a diff's files viewed, and unmarks one: each member's own, kept across
/// starting over (the files' changes the same), refused for a file the diff doesn't hold. A
/// file whose change changed since reads unviewed (src/diffs/views.rs, its unit tests).
fn marks_files_viewed_each_members_own(test: &Test) {
    let acme = acme(test);
    let diff = start(test, &acme, &acme.omar);
    let views = format!("/v1/orgs/{}/diffs/{}/views", acme.org, text(&diff["id"]));
    let mark = |by: &Person, paths: Value, viewed: bool| {
        test.by(by)
            .put(&views, json!({ "paths": paths, "viewed": viewed }))
    };

    assert_eq!(test.by(&acme.omar).get(&views).body, json!({ "paths": [] }));
    let marked = mark(
        &acme.omar,
        json!(["desktop/src/page.tsx", "api/migrations/0047_diffs.sql"]),
        true,
    );
    assert_eq!(marked.status, StatusCode::OK, "{marked:?}");
    assert_eq!(
        marked.body["paths"],
        json!(["api/migrations/0047_diffs.sql", "desktop/src/page.tsx"]),
        "in the diff's order"
    );
    assert_eq!(
        test.by(&acme.jane).get(&views).body,
        json!({ "paths": [] }),
        "omar's own"
    );
    let unmarked = mark(&acme.omar, json!(["desktop/src/page.tsx"]), false);
    assert_eq!(
        unmarked.body["paths"],
        json!(["api/migrations/0047_diffs.sql"])
    );
    let unknown = mark(&acme.omar, json!(["nowhere.rs"]), true);
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        unknown.error(),
        "`nowhere.rs` isn't one of this diff's files."
    );

    // Started over, the files' changes the same: still viewed on the new diff; the old one's
    // files are gone.
    let again = start(test, &acme, &acme.jane);
    let newer = format!("/v1/orgs/{}/diffs/{}/views", acme.org, text(&again["id"]));
    assert_eq!(
        test.by(&acme.omar).get(&newer).body["paths"],
        json!(["api/migrations/0047_diffs.sql"])
    );
    assert_eq!(test.by(&acme.omar).get(&views).status, StatusCode::GONE);
}

/// Any member lists a PR's files as GitHub has them now, before any diff: in GitHub's order, with
/// the commits read; nothing is kept, so no diff starts.
fn lists_a_pull_requests_files_before_any_diff(test: &Test) {
    let acme = acme(test);
    let files = test.by(&acme.omar).get(&format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/files",
        acme.org, acme.app
    ));

    assert_eq!(files.status, StatusCode::OK, "{files:?}");
    assert_eq!(
        (&files.body["headSha"], &files.body["baseSha"]),
        (&json!("9f3c1d2"), &json!("1d5fe91"))
    );
    let paths: Vec<&Value> = files.body["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| &file["path"])
        .collect();
    assert_eq!(
        paths,
        [
            "api/migrations/0047_diffs.sql",
            "desktop/src/page.tsx",
            "api/tests/diffs.rs"
        ]
    );
    let diffs = test.by(&acme.omar).get(&format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/diffs",
        acme.org, acme.app
    ));
    assert_eq!(diffs.body, json!({ "diffs": [] }), "none started");
}

/// Any member reads a repository's file at a commit, as GitHub has it there; none where the
/// commit has no such file. Refused without a path, or for a ref that isn't a commit's SHA.
fn reads_a_repository_file_at_a_commit(test: &Test) {
    let acme = acme(test);
    let content = |query: &str| {
        test.by(&acme.jane).get(&format!(
            "/v1/orgs/{}/repositories/{}/contents?{query}",
            acme.org, acme.app
        ))
    };

    // page.tsx: "a\n" at the base, "b\n" at the head, in base64 as GitHub gives it.
    for (sha, base64) in [("1d5fe91", "YQo="), ("9f3c1d2", "Ygo=")] {
        test.api.github.answer(
            &acme.token,
            &format!("GET /repos/acme/app/contents/desktop/src/page.tsx?ref={sha}"),
            json!({ "type": "file", "encoding": "base64", "content": base64 }),
        );
    }
    assert_eq!(
        content("path=desktop/src/page.tsx&ref=1d5fe91").body,
        json!({ "text": "a\n" })
    );
    assert_eq!(
        content("path=desktop/src/page.tsx&ref=9f3c1d2").body,
        json!({ "text": "b\n" })
    );

    // The migration isn't at the base: none.
    assert_eq!(
        content("path=api/migrations/0047_diffs.sql&ref=1d5fe91").body,
        json!({ "text": null })
    );

    // No path; a branch rather than a commit, never asked of GitHub.
    assert_eq!(content("ref=1d5fe91").status, StatusCode::BAD_REQUEST);
    let branch = content("path=desktop/src/page.tsx&ref=main");
    assert_eq!(branch.status, StatusCode::BAD_REQUEST);
    let asked = test.api.github.asked_with(&acme.token);
    assert!(!asked.iter().any(|one| one.request.contains("ref=main")));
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
    let pull_files = format!(
        "/v1/orgs/{}/repositories/{}/pulls/118/files",
        acme.org, acme.app
    );

    for answer in [
        test.by(&lina).post(&pull, json!({})),
        test.by(&lina).get(&pull),
        test.by(&lina).get(&one),
        test.by(&lina).get(&format!("{one}/files")),
        test.by(&lina).get(&format!(
            "/v1/orgs/{}/repositories/{}/contents?path=a.svg&ref=9f3c1d2",
            acme.org, acme.app
        )),
        test.by(&lina).get(&pull_files),
        test.by(&lina).post(
            &format!("/v1/orgs/{}/diffs/lease", acme.org),
            json!({ "device": "Lina's laptop" }),
        ),
        test.by(&lina).post(
            &format!("{one}/fail"),
            json!({ "lease": "any", "error": "x" }),
        ),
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
            leases_a_diff_to_one_desktop_of_its_starter,
            builds_a_diff_from_an_answer_checked_and_put_in_order,
            refuses_a_superseded_build_its_writes,
            fails_a_diff_its_desktop_could_not_build,
            marks_files_viewed_each_members_own,
            lists_a_pull_requests_files_before_any_diff,
            reads_a_repository_file_at_a_commit,
            hides_the_diffs_from_outside_the_org,
        ],
    );
}
