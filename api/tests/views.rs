//! The profile view routes (src/views.rs), called over HTTP on the real build (packages/testing):
//! the views of a member's profile by the org's leads, read again and again from LinkedIn's page,
//! each member's own.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;
/// When the page is read in these tests.
const READ: i64 = 1_792_000_000_000;

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Viewing {
    fn viewed(&self, org: &str, viewers: Value) -> Vec<(String, usize)>;
}

impl Viewing for As<'_> {
    /// Records what the page shows, and the lead names (their profiles' slugs) whose views changed,
    /// with how many views each has.
    fn viewed(&self, org: &str, viewers: Value) -> Vec<(String, usize)> {
        let answer = self.post(
            &format!("/v1/orgs/{org}/profile-views"),
            json!({ "viewers": viewers }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        leads(&answer.body)
    }
}

/// The leads of an answer, each as their profile's slug and how many views they have.
fn leads(body: &Value) -> Vec<(String, usize)> {
    body["leads"]
        .as_array()
        .expect("a list of leads")
        .iter()
        .map(|lead| {
            let url = text(&lead["lead"]["linkedinUrl"]);
            let slug = url
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap()
                .to_string();
            (slug, lead["views"].as_array().unwrap().len())
        })
        .collect()
}

/// A viewer as the page shows them, `ago` before it is read, rounded to `precision`.
fn viewer(slug: &str, ago: i64, precision: i64) -> Value {
    json!({
        "profile": format!("https://www.linkedin.com/in/{slug}/"),
        "headline": " CTO at Acme ",
        "viewedAt": READ - ago,
        "precision": precision,
    })
}

/// A view read again on a later visit is the same view; a more precise reading of it is kept; a
/// view outside either's precision is another; a viewer who is no lead is passed over.
fn records_each_view_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    for slug in ["jane-doe", "omar-k"] {
        let added = test.by(&jane).post(
            &format!("/v1/orgs/{org}/leads"),
            json!({ "text": format!("https://www.linkedin.com/in/{slug}") }),
        );
        assert_eq!(added.status, StatusCode::OK);
    }
    let by = test.by(&jane);

    assert_eq!(
        by.viewed(
            &org,
            json!([
                viewer("jane-doe", 3 * DAY, DAY),
                viewer("stranger", DAY, DAY),
                viewer("omar-k", 48 * MINUTE, MINUTE),
            ])
        ),
        [("jane-doe".to_string(), 1), ("omar-k".to_string(), 1)]
    );
    // The page a day later: the same views, a day further back, less precise.
    assert!(
        by.viewed(
            &org,
            json!([
                viewer("jane-doe", 3 * DAY + 600_000, DAY),
                viewer("omar-k", DAY, DAY)
            ])
        )
        .is_empty()
    );
    // Jane's view, read more precisely; and a new one of hers, an hour ago.
    assert_eq!(
        by.viewed(
            &org,
            json!([
                viewer("jane-doe", 3 * DAY - 30 * MINUTE, MINUTE),
                viewer("jane-doe", 60 * MINUTE, MINUTE)
            ])
        ),
        [("jane-doe".to_string(), 2)]
    );
    let refused = by.post(
        &format!("/v1/orgs/{org}/profile-views"),
        json!({ "viewers": [viewer("jane-doe", DAY, 0)] }),
    );
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);

    let since = by.get(&format!(
        "/v1/orgs/{org}/profile-views?since={}",
        READ - 2 * DAY
    ));
    // The latest viewer first: Omar, 48 minutes ago, then Jane, an hour ago.
    assert_eq!(
        leads(&since.body),
        [("omar-k".to_string(), 1), ("jane-doe".to_string(), 2)]
    );
    let janes = &since.body["leads"][1]["views"];
    assert_eq!(janes[1]["precision"], json!(MINUTE), "the precise reading");
    assert_eq!(janes[1]["headline"], "CTO at Acme");

    let viewers = by.post(
        &format!("/v1/orgs/{org}/profile-views/viewers"),
        json!({ "profiles": ["linkedin.com/in/omar-k", "stranger", "https://www.linkedin.com/in/omar-k/"] }),
    );
    assert_eq!(leads(&viewers.body), [("omar-k".to_string(), 1)]);
}

/// Each member's views are their own: another member reads none of them. Outside the org,
/// nothing of it exists.
fn keeps_each_members_views_their_own(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({ "text": "https://www.linkedin.com/in/jane-doe" }),
    );
    assert_eq!(added.status, StatusCode::OK);
    test.by(&jane)
        .viewed(&org, json!([viewer("jane-doe", DAY, DAY)]));

    let omars = test.by(&omar).get(&format!("/v1/orgs/{org}/profile-views"));
    assert!(leads(&omars.body).is_empty());
    let shown = test.by(&omar).post(
        &format!("/v1/orgs/{org}/profile-views/viewers"),
        json!({ "profiles": ["linkedin.com/in/jane-doe"] }),
    );
    assert_eq!(leads(&shown.body), [("jane-doe".to_string(), 0)]);

    assert_eq!(
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/profile-views"))
            .status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        7,
        &tests![records_each_view_once, keeps_each_members_views_their_own],
    );
}
