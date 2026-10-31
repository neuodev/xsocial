//! The GitHub routes (src/repositories.rs, src/github.rs), called over HTTP on the real build
//! (packages/testing): the org's repositories, which its admins list and any member reads; its
//! GitHub token, which only ever shows as its hint; and the questions its members' agents ask
//! GitHub with it, which only read, asked of a stand-in (packages/testing/src/github.rs).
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

/// A member asks GitHub a query with the org's token, which GitHub receives with its variables
/// and answers as it came; a mutation or a subscription is never sent.
fn asks_github_a_query_with_the_orgs_token(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let token = format!("github_pat_{org}");
    let set = test.by(&jane).put(
        &format!("/v1/orgs/{org}/secrets/github-token"),
        json!({ "value": token }),
    );
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    let path = format!("/v1/orgs/{org}/github/graphql");
    let query =
        "query Merged($q: String!) { search(query: $q, type: ISSUE, first: 20) { issueCount } }";

    let answered = test.by(&omar).post(
        &path,
        json!({ "query": query, "variables": { "q": "repo:acme/app is:pr is:merged" } }),
    );
    assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
    assert_eq!(answered.body["data"]["asked"]["query"], query, "as it came");
    assert_eq!(answered.body["errors"], json!([]));
    let asked = test.api.github.asked_with(&token);
    assert_eq!(asked.len(), 1);
    let one = asked.first().unwrap();
    assert_eq!(one.request, "POST /graphql");
    assert_eq!(
        one.user_agent, "xsocial",
        "GitHub refuses a request without one"
    );
    assert_eq!(
        one.body["variables"],
        json!({ "q": "repo:acme/app is:pr is:merged" })
    );

    for document in [
        "mutation { addStar(input: { starrableId: \"x\" }) { clientMutationId } }",
        "query A { a } subscription B { b }",
        "  ",
    ] {
        let refused = test.by(&omar).post(&path, json!({ "query": document }));
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{document}");
    }
    assert_eq!(
        test.by(&omar)
            .post(&path, json!({ "query": "mutation { a }" }))
            .error(),
        "The agent's GitHub access only reads: ask a query, never a mutation or a subscription."
    );
    assert_eq!(test.api.github.asked_with(&token).len(), 1, "none sent");
}

/// Without a token, GitHub isn't asked; with one GitHub refuses, it says why and what to do;
/// someone outside the org asks nothing.
fn says_why_github_was_not_asked_or_refused(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/github/graphql");
    let ask = || {
        test.by(&omar)
            .post(&path, json!({ "query": "{ viewer { login } }" }))
    };

    let none = ask();
    assert_eq!(none.status, StatusCode::CONFLICT);
    assert!(none.error().contains("no GitHub token yet"), "{none:?}");

    let secret = format!("/v1/orgs/{org}/secrets/github-token");
    test.by(&jane)
        .put(&secret, json!({ "value": "refuse-401" }));
    let bad = ask();
    assert_eq!(bad.status, StatusCode::BAD_GATEWAY);
    assert_eq!(
        bad.error(),
        "GitHub refused the org's token (Bad credentials): an admin sets a working one in \
         Settings, under GitHub."
    );
    test.by(&jane)
        .put(&secret, json!({ "value": "refuse-403" }));
    assert_eq!(
        ask().error(),
        "GitHub refused (403): Refused by the stand-in."
    );

    let lina = test.person("lina");
    let outside = test
        .by(&lina)
        .post(&path, json!({ "query": "{ viewer { login } }" }));
    assert_eq!(outside.status, StatusCode::NOT_FOUND);
}

/// Lists acme/app for Jane's org; its id.
fn add_app(test: &Test, jane: &Person, org: &str) -> String {
    let added = test.by(jane).post(
        &format!("/v1/orgs/{org}/repositories"),
        json!({ "repository": "acme/app", "description": "The app" }),
    );
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    added.body["id"].as_str().unwrap().to_string()
}

/// An admin sets a repository's layers, the whole list in its order, trimmed; a member reads
/// them but changes none; a new list replaces the old, and none clears them.
fn sets_a_repositorys_layers_whole_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let app = add_app(test, &jane, &org);
    let path = format!("/v1/orgs/{org}/repositories/{app}/layers");

    assert_eq!(test.by(&omar).get(&path).body, json!({ "layers": [] }));
    let set = test.by(&jane).put(
        &path,
        json!({ "layers": [
            { "name": " Schema ", "description": "SQL migrations under api/migrations " },
            { "name": "Models", "description": "Queries under api/src/models" },
            { "name": "UI", "description": "React under desktop/src" },
        ] }),
    );
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    assert_eq!(set.body["layers"][0]["name"], "Schema", "trimmed");
    let names = |body: &Value| -> Vec<String> {
        body["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|layer| layer["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        names(&test.by(&omar).get(&path).body),
        ["Schema", "Models", "UI"]
    );

    // Each kept layer has an id, and keeps it renamed and moved; one left out goes.
    let id_of = |body: &Value, at: usize| body["layers"][at]["id"].as_str().unwrap().to_string();
    let (schema, ui) = (id_of(&set.body, 0), id_of(&set.body, 2));
    assert_ne!(schema, ui);
    let reordered = test.by(&jane).put(
        &path,
        json!({ "layers": [
            { "id": ui, "name": "Web", "description": "React under desktop/src" },
            { "id": schema, "name": "Schema", "description": "SQL migrations" },
            { "name": "Docs", "description": "The docs folder" },
        ] }),
    );
    assert_eq!(reordered.status, StatusCode::OK, "{reordered:?}");
    let read = test.by(&omar).get(&path).body;
    assert_eq!(names(&read), ["Web", "Schema", "Docs"], "replaced whole");
    assert_eq!(id_of(&read, 0), ui, "renamed and moved, its id kept");
    assert_eq!(id_of(&read, 1), schema);
    let stranger = test.by(&jane).put(
        &path,
        json!({ "layers": [ { "id": "nothing", "name": "UI", "description": "x" } ] }),
    );
    assert_eq!(stranger.status, StatusCode::BAD_REQUEST);
    assert!(
        stranger
            .error()
            .starts_with("No layer nothing in this repository")
    );

    let by_omar = test.by(&omar).put(&path, json!({ "layers": [] }));
    assert_eq!(by_omar.status, StatusCode::FORBIDDEN);
    assert_eq!(
        test.by(&jane).put(&path, json!({ "layers": [] })).status,
        StatusCode::OK
    );
    assert_eq!(test.by(&omar).get(&path).body, json!({ "layers": [] }));

    let gone = format!("/v1/orgs/{org}/repositories/nothing/layers");
    assert_eq!(test.by(&omar).get(&gone).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&jane).put(&gone, json!({ "layers": [] })).status,
        StatusCode::NOT_FOUND
    );
}

/// A list is refused whole, saying why, when one layer won't do, and the layers kept stay.
fn refuses_layers_it_cannot_keep(test: &Test) {
    let (jane, _, org) = jane_and_omar(test);
    let app = add_app(test, &jane, &org);
    let path = format!("/v1/orgs/{org}/repositories/{app}/layers");
    let first = json!({ "layers": [ { "name": "Schema", "description": "SQL migrations" } ] });
    let kept = test.by(&jane).put(&path, first);
    assert_eq!(kept.status, StatusCode::OK, "{kept:?}");
    let set = |layers: Value| test.by(&jane).put(&path, json!({ "layers": layers }));

    let twice = set(json!([
        { "name": "Schema", "description": "x" },
        { "name": "schema", "description": "y" },
    ]));
    assert_eq!(twice.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        twice.error(),
        "Two layers are named \"schema\"; give each its own name."
    );
    let many: Vec<Value> = (0..13)
        .map(|n| json!({ "name": format!("L{n}"), "description": "x" }))
        .collect();
    for layers in [
        json!(many),
        json!([{ "name": "  ", "description": "x" }]),
        json!([{ "name": "Other", "description": "x" }]),
        json!([{ "name": "Schema", "description": " " }]),
        json!([{ "name": "Schema", "description": "x", "order": 1 }]),
    ] {
        let refused = set(layers.clone());
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{layers}");
    }
    assert_eq!(
        test.by(&jane).get(&path).body,
        kept.body,
        "the layers kept stay"
    );
}

/// Someone outside the org reads and sets none of its repositories' layers.
fn hides_the_layers_from_outside_the_org(test: &Test) {
    let (jane, _, org) = jane_and_omar(test);
    let app = add_app(test, &jane, &org);
    let path = format!("/v1/orgs/{org}/repositories/{app}/layers");
    let lina = test.person("lina");

    assert_eq!(test.by(&lina).get(&path).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&lina).put(&path, json!({ "layers": [] })).status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        25,
        &tests![
            lists_an_orgs_repositories_by_its_admins,
            refuses_a_repository_it_cannot_list,
            keeps_the_github_token_sealed,
            hides_the_repositories_from_outside_the_org,
            asks_github_a_query_with_the_orgs_token,
            says_why_github_was_not_asked_or_refused,
            sets_a_repositorys_layers_whole_by_its_admins,
            refuses_layers_it_cannot_keep,
            hides_the_layers_from_outside_the_org,
        ],
    );
}
