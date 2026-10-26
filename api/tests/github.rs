//! The GitHub routes (src/github.rs), called over HTTP on the real build (packages/testing): the
//! org's repositories, which its admins list and any member reads, and its GitHub token, which
//! only ever shows as its hint.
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

/// An admin lists repositories by any of their addresses, says anew what one is and takes one
/// off; a member reads them but changes none.
fn lists_an_orgs_repositories_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/repositories");

    assert_eq!(
        test.by(&omar).get(&path).body,
        json!({ "repositories": [] })
    );
    let app = test.by(&jane).post(
        &path,
        json!({
            "repository": " https://github.com/acme/app/pull/12 ",
            "description": " The desktop app and API ",
            "context": "  Features ship as PRs merged into main.  ",
        }),
    );
    assert_eq!(app.status, StatusCode::CREATED, "{app:?}");
    assert_eq!(app.body["owner"], "acme");
    assert_eq!(app.body["name"], "app");
    assert_eq!(app.body["description"], "The desktop app and API");
    assert_eq!(
        app.body["context"],
        "Features ship as PRs merged into main."
    );
    let api = test.by(&jane).post(
        &path,
        json!({ "repository": "acme/api", "description": "The backend", "context": "  " }),
    );
    assert_eq!(api.body["context"], Value::Null, "blank is none");

    let listed = test.by(&omar).get(&path);
    let names: Vec<&str> = listed.body["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|repository| repository["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["api", "app"], "by owner and name");

    let id = app.body["id"].as_str().unwrap();
    let one = format!("{path}/{id}");
    let changed = test
        .by(&jane)
        .put(&one, json!({ "description": "The app", "context": null }));
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["description"], "The app");
    assert_eq!(changed.body["context"], Value::Null);
    assert_eq!(changed.body["name"], "app", "its name stays");

    assert_eq!(
        test.by(&omar)
            .post(
                &path,
                json!({ "repository": "acme/www", "description": "x" })
            )
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&omar)
            .put(&one, json!({ "description": "x" }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(test.by(&omar).delete(&one).status, StatusCode::FORBIDDEN);
    assert_eq!(test.by(&jane).delete(&one).status, StatusCode::NO_CONTENT);
    assert_eq!(test.by(&jane).delete(&one).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&jane)
            .put(&one, json!({ "description": "x" }))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// A repository is refused when it names none on GitHub, is listed already whatever its case,
/// says too little or too much of itself, or would go past the most an org lists.
fn refuses_a_repository_it_cannot_list(test: &Test) {
    let (jane, _, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/repositories");
    let add = |repository: &str, description: &str| {
        test.by(&jane).post(
            &path,
            json!({ "repository": repository, "description": description }),
        )
    };

    assert_eq!(add("acme/app", "The app").status, StatusCode::CREATED);
    let twice = add("https://github.com/ACME/App.git", "The app");
    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(twice.error(), "ACME/App is listed already.");
    for (repository, description) in [
        ("acme", "The app"),
        ("https://gitlab.com/acme/app", "The app"),
        ("acme/my app", "The app"),
        ("acme/www", "  "),
        ("acme/www", &"x".repeat(301) as &str),
    ] {
        let answer = add(repository, description);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{repository}");
    }
    assert_eq!(
        test.by(&jane)
            .post(
                &path,
                json!({ "repository": "acme/www", "description": "x", "owner": "acme" }),
            )
            .status,
        StatusCode::BAD_REQUEST,
        "no field of its own"
    );

    // 20 at most: 19 more on top of acme/app, then one too many.
    for n in 1..20 {
        assert_eq!(add(&format!("acme/r{n}"), "x").status, StatusCode::CREATED);
    }
    let full = add("acme/r20", "x");
    assert_eq!(full.status, StatusCode::CONFLICT);
    assert!(full.error().contains("at most 20"), "{full:?}");
}

/// An admin sets the org's GitHub token, shown only by its hint, which never leaves the API
/// whole; one plainly no token is refused.
fn keeps_the_github_token_sealed(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let secret = format!("/v1/orgs/{org}/secrets/github-token");
    let token = "github_pat_11ABCDEFG0aBcDeFgHiJkLmNoPqRsTuVwXyZ";

    let set = test.by(&jane).put(&secret, json!({ "value": token }));
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    assert_eq!(set.body, json!({ "hint": "github_pat_1…wXyZ" }));
    let settings = test.by(&omar).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(settings.body["secrets"]["githubToken"], "github_pat_1…wXyZ");
    assert_eq!(test.by(&omar).get(&secret).status, StatusCode::FORBIDDEN);
    assert_eq!(test.by(&jane).get(&secret).status, StatusCode::FORBIDDEN);

    for value in ["https://github.com/settings/tokens", "ghp_abc def"] {
        let answer = test.by(&jane).put(&secret, json!({ "value": value }));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{value}");
    }
    assert_eq!(
        test.by(&omar)
            .put(&secret, json!({ "value": token }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&jane).delete(&secret).status,
        StatusCode::NO_CONTENT
    );
    let cleared = test.by(&omar).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(cleared.body["secrets"]["githubToken"], Value::Null);
}

/// Someone outside the org finds none of its repositories.
fn hides_the_repositories_from_outside_the_org(test: &Test) {
    let (jane, _, org) = jane_and_omar(test);
    let lina = test.person("lina");
    let path = format!("/v1/orgs/{org}/repositories");
    let added = test.by(&jane).post(
        &path,
        json!({ "repository": "acme/app", "description": "x" }),
    );
    let one = format!("{path}/{}", added.body["id"].as_str().unwrap());

    for answer in [
        test.by(&lina).get(&path),
        test.by(&lina).post(
            &path,
            json!({ "repository": "acme/www", "description": "x" }),
        ),
        test.by(&lina).put(&one, json!({ "description": "x" })),
        test.by(&lina).delete(&one),
    ] {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

fn main() {
    support::people::run(
        25,
        &tests![
            lists_an_orgs_repositories_by_its_admins,
            refuses_a_repository_it_cannot_list,
            keeps_the_github_token_sealed,
            hides_the_repositories_from_outside_the_org,
        ],
    );
}
