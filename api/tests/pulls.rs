//! The pull requests carrying out issues (src/issues/pulls.rs), over HTTP on the real build
//! (packages/testing): an issue linked to PRs of the org's repositories by their reference,
//! address or ids, each read live from GitHub, which is a stand-in here answering as GitHub would
//! (packages/testing/src/github.rs, `answer`); the links shown even when GitHub can't be asked;
//! the picker's search of the listed repositories; and what each refuses.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test, text};

/// Jane's org, Acme, with Omar a member of it, its GitHub token (one of its own, so the
/// stand-in's answers are its alone), and its repositories acme/app and acme/www by id.
struct Acme {
    jane: Person,
    omar: Person,
    org: String,
    token: String,
    app: String,
    www: String,
}

fn acme(test: &Test) -> Acme {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);

    // The token, then the two repositories, as an admin sets them in Settings.
    let token = format!("github_pat_{org}");
    let set = test.by(&jane).put(
        &format!("/v1/orgs/{org}/secrets/github-token"),
        json!({ "value": token }),
    );
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    let list = |repository: &str| {
        let added = test.by(&jane).post(
            &format!("/v1/orgs/{org}/repositories"),
            json!({ "repository": repository, "description": "x" }),
        );
        assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
        text(&added.body["id"])
    };
    let (app, www) = (list("acme/app"), list("acme/www"));

    Acme {
        jane,
        omar,
        org,
        token,
        app,
        www,
    }
}

/// A PR as GitHub answers it: `owner/name#number`, open.
fn node(owner: &str, name: &str, number: u32) -> Value {
    json!({
        "number": number, "title": format!("PR {number}"), "state": "OPEN", "isDraft": false,
        "url": format!("https://github.com/{owner}/{name}/pull/{number}"),
        "createdAt": "2026-10-30T12:00:00Z", "updatedAt": "2026-10-30T13:00:00Z",
        "author": { "login": "jane", "avatarUrl": "https://avatars.githubusercontent.com/u/1" },
        "headRefName": "feat/pulls", "baseRefName": "main", "headRefOid": "9f3c",
        "additions": 412, "deletions": 37, "changedFiles": 14,
        "repository": { "owner": { "login": owner }, "name": name },
    })
}

/// Has the stand-in answer Acme's questions about its PRs with acme/app#118 and acme/www#7,
/// whichever it asked about.
fn github_has_118_and_7(test: &Test, acme: &Acme) {
    test.api.github.answer(
        &acme.token,
        "query Pulls",
        json!({ "data": {
            "p0": { "pullRequest": node("acme", "app", 118) },
            "p1": { "pullRequest": node("acme", "www", 7) },
        } }),
    );
}

/// Adds an issue to `org`, by Jane; its number.
fn add_issue(test: &Test, acme: &Acme) -> i64 {
    let added = test.by(&acme.jane).post(
        &format!("/v1/orgs/{}/issues", acme.org),
        json!({ "title": "Link issues to their pull requests" }),
    );
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    added.body["number"].as_i64().unwrap()
}

/// The numbers of an issue's linked PRs, in the order they were linked.
fn numbers(links: &Value) -> Vec<i64> {
    links["pulls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["number"].as_i64().unwrap())
        .collect()
}

/// A member links an issue to PRs by their address or by repository and number, each read live
/// from GitHub; lists them in the order linked; unlinks one; and a repository taken off the list
/// takes its links with it.
fn links_an_issue_to_its_pull_requests_read_live(test: &Test) {
    let acme = acme(test);
    github_has_118_and_7(test, &acme);
    let number = add_issue(test, &acme);
    let pulls = format!("/v1/orgs/{}/issues/{number}/pulls", acme.org);

    assert_eq!(
        test.by(&acme.omar).get(&pulls).body,
        json!({ "pulls": [], "problem": null })
    );
    let app = test.by(&acme.omar).post(
        &pulls,
        json!({ "url": "https://github.com/acme/app/pull/118/files" }),
    );
    assert_eq!(app.status, StatusCode::CREATED, "{app:?}");
    assert_eq!(app.body["repositoryId"], json!(acme.app));
    assert_eq!(app.body["number"], 118);
    assert_eq!(app.body["linkedBy"], json!(acme.omar.id));
    assert_eq!(app.body["pull"]["title"], "PR 118");
    assert_eq!(app.body["pull"]["state"], "open");
    assert_eq!(app.body["pull"]["headRef"], "feat/pulls");
    let asked = test.api.github.asked_with(&acme.token);
    let query = text(&asked.last().unwrap().body["query"]);
    assert!(
        query.contains(
            "p0: repository(owner: \"acme\", name: \"app\") {\n\t\tpullRequest(number: 118)"
        ),
        "asked under its alias: {query}"
    );
    let www = test
        .by(&acme.jane)
        .post(&pulls, json!({ "repositoryId": acme.www, "number": 7 }));
    assert_eq!(www.status, StatusCode::CREATED, "{www:?}");

    let listed = test.by(&acme.omar).get(&pulls);
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(numbers(&listed.body), [118, 7], "in the order linked");
    assert_eq!(listed.body["problem"], Value::Null);
    assert_eq!(
        listed.body["pulls"][1]["pull"]["url"],
        "https://github.com/acme/www/pull/7"
    );

    let unlink = format!("{pulls}/{}/118", acme.app);
    assert_eq!(
        test.by(&acme.omar).delete(&unlink).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&acme.omar).delete(&unlink).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(numbers(&test.by(&acme.omar).get(&pulls).body), [7]);

    let repository = format!("/v1/orgs/{}/repositories/{}", acme.org, acme.www);
    assert_eq!(
        test.by(&acme.jane).delete(&repository).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        numbers(&test.by(&acme.omar).get(&pulls).body),
        Vec::<i64>::new()
    );
}

/// A link is refused when it names no PR, both ways at once, a repository the org doesn't list,
/// a PR GitHub doesn't have, or one linked already.
fn refuses_a_link_it_cannot_make(test: &Test) {
    let acme = acme(test);
    github_has_118_and_7(test, &acme);
    let number = add_issue(test, &acme);
    let pulls = format!("/v1/orgs/{}/issues/{number}/pulls", acme.org);
    let link = |body: Value| test.by(&acme.omar).post(&pulls, body);

    assert_eq!(
        link(json!({ "url": "acme/app#118" })).status,
        StatusCode::CREATED
    );
    let twice = link(json!({ "url": "https://github.com/ACME/App/pull/118" }));
    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(
        twice.error(),
        format!("acme/app#118 is linked to #{number} already.")
    );

    let missing = link(json!({ "url": "acme/app#999" }));
    assert_eq!(missing.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        missing.error(),
        "acme/app has no pull request #999 the org's GitHub token can see."
    );
    let unlisted = link(json!({ "url": "acme/api#1" }));
    assert_eq!(unlisted.status, StatusCode::BAD_REQUEST);
    assert!(
        unlisted
            .error()
            .starts_with("acme/api isn't one of the org's repositories")
    );
    for body in [
        json!({}),
        json!({ "url": "acme/app" }),
        json!({ "url": "acme/app#7", "number": 7 }),
        json!({ "repositoryId": acme.app }),
        json!({ "repositoryId": acme.app, "number": 0 }),
        json!({ "repositoryId": "nothing", "number": 7 }),
        json!({ "url": "acme/app#7", "issue": 4 }),
    ] {
        assert_eq!(link(body.clone()).status, StatusCode::BAD_REQUEST, "{body}");
    }
    let nowhere = format!("/v1/orgs/{}/issues/999/pulls", acme.org);
    assert_eq!(
        test.by(&acme.omar)
            .post(&nowhere, json!({ "url": "acme/app#118" }))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// An issue's links show even when GitHub can't be asked, each without its PR, saying why; a new
/// one can't be made then.
fn shows_the_links_when_github_cannot_be_asked(test: &Test) {
    let acme = acme(test);
    github_has_118_and_7(test, &acme);
    let number = add_issue(test, &acme);
    let pulls = format!("/v1/orgs/{}/issues/{number}/pulls", acme.org);
    let made = test
        .by(&acme.omar)
        .post(&pulls, json!({ "url": "acme/app#118" }));
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");

    let secret = format!("/v1/orgs/{}/secrets/github-token", acme.org);
    test.by(&acme.jane)
        .put(&secret, json!({ "value": "refuse-403" }));
    let refused = test.by(&acme.omar).get(&pulls);
    assert_eq!(refused.status, StatusCode::OK, "{refused:?}");
    assert_eq!(numbers(&refused.body), [118]);
    assert_eq!(refused.body["pulls"][0]["pull"], Value::Null);
    assert_eq!(
        refused.body["problem"],
        "GitHub refused (403): Refused by the stand-in."
    );

    assert_eq!(
        test.by(&acme.jane).delete(&secret).status,
        StatusCode::NO_CONTENT
    );
    let none = test.by(&acme.omar).get(&pulls);
    assert!(
        text(&none.body["problem"]).contains("no GitHub token yet"),
        "{none:?}"
    );
    let link = test
        .by(&acme.omar)
        .post(&pulls, json!({ "url": "acme/www#7" }));
    assert_eq!(link.status, StatusCode::CONFLICT);
}

/// The picker searches the listed repositories' PRs, latest updated first, a page at a time,
/// keeping only PRs of the listed repositories; none without asking while none is listed.
fn searches_the_listed_repositories_pull_requests(test: &Test) {
    let acme = acme(test);
    let search = format!("/v1/orgs/{}/pulls", acme.org);
    test.api.github.answer(
        &acme.token,
        "query Search",
        json!({ "data": { "search": {
            "pageInfo": { "hasNextPage": true, "endCursor": "Y3Vyc29y" },
            "nodes": [node("acme", "app", 118), {}, node("other", "app", 5)],
        } } }),
    );

    let page = test
        .by(&acme.omar)
        .get(&format!("{search}?search=hiring&limit=10&cursor=abc"));
    assert_eq!(page.status, StatusCode::OK, "{page:?}");
    let found: Vec<i64> = page.body["pulls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pull| pull["number"].as_i64().unwrap())
        .collect();
    assert_eq!(found, [118], "a PR of the org's repositories only");
    assert_eq!(page.body["next"], "Y3Vyc29y");
    let asked = test.api.github.asked_with(&acme.token);
    assert_eq!(
        asked.last().unwrap().body["variables"],
        json!({
            "q": "is:pr repo:acme/app repo:acme/www hiring sort:updated-desc",
            "first": 10,
            "after": "abc",
        })
    );
    let one = test
        .by(&acme.omar)
        .get(&format!("{search}?repository={}", acme.app));
    assert_eq!(one.status, StatusCode::OK, "{one:?}");
    assert_eq!(
        test.api.github.asked_with(&acme.token).last().unwrap().body["variables"]["q"],
        "is:pr repo:acme/app sort:updated-desc"
    );

    for query in [
        "?repository=nothing".to_string(),
        "?limit=51".to_string(),
        format!("?search={}", "x".repeat(201)),
    ] {
        let refused = test.by(&acme.omar).get(&format!("{search}{query}"));
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{query}");
    }

    for id in [&acme.app, &acme.www] {
        let repository = format!("/v1/orgs/{}/repositories/{id}", acme.org);
        assert_eq!(
            test.by(&acme.jane).delete(&repository).status,
            StatusCode::NO_CONTENT
        );
    }
    let asked = test.api.github.asked_with(&acme.token).len();
    assert_eq!(
        test.by(&acme.omar).get(&search).body,
        json!({ "pulls": [], "next": null })
    );
    assert_eq!(
        test.api.github.asked_with(&acme.token).len(),
        asked,
        "GitHub not asked"
    );
}

/// Someone outside the org finds none of its issues' PRs, and searches none of its repositories.
fn hides_the_pull_requests_from_outside_the_org(test: &Test) {
    let acme = acme(test);
    github_has_118_and_7(test, &acme);
    let number = add_issue(test, &acme);
    let pulls = format!("/v1/orgs/{}/issues/{number}/pulls", acme.org);
    let made = test
        .by(&acme.omar)
        .post(&pulls, json!({ "url": "acme/app#118" }));
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
    let lina = test.person("lina");

    for answer in [
        test.by(&lina).get(&pulls),
        test.by(&lina).post(&pulls, json!({ "url": "acme/www#7" })),
        test.by(&lina).delete(&format!("{pulls}/{}/118", acme.app)),
        test.by(&lina).get(&format!("/v1/orgs/{}/pulls", acme.org)),
    ] {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

fn main() {
    support::people::run(
        31,
        &tests![
            links_an_issue_to_its_pull_requests_read_live,
            refuses_a_link_it_cannot_make,
            shows_the_links_when_github_cannot_be_asked,
            searches_the_listed_repositories_pull_requests,
            hides_the_pull_requests_from_outside_the_org,
        ],
    );
}
