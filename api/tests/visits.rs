//! The visit routes (src/visits.rs), called over HTTP on the real build (packages/testing): the
//! LinkedIn pages a member's account viewed, recorded by the extension as Xsocial's or their own
//! and by the window as Xsocial's, counted against the limits the org set for their LinkedIn plan.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test};

const MINUTE_MS: i64 = 60_000;

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Visiting {
    fn record_visits(&self, org: &str, visits: Value) -> u64;
    fn read_visits(&self, org: &str) -> Value;
}

impl Visiting for As<'_> {
    /// Records `visits` as the extension sends them, and returns how many were new.
    fn record_visits(&self, org: &str, visits: Value) -> u64 {
        let answer = self.post(
            &format!("/v1/orgs/{org}/visits"),
            json!({ "visits": visits }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["recorded"].as_u64().expect("a count")
    }

    /// Reads their own visits.
    fn read_visits(&self, org: &str) -> Value {
        let answer = self.get(&format!("/v1/orgs/{org}/me/visits"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }
}

/// Returns the time now, in milliseconds, as the API reads it.
fn read_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Builds a visit as the extension sends it: `id`, of `url`, from `source`, a minute ago.
fn send_visit(id: &str, url: &str, source: &str) -> Value {
    send_visit_at(id, url, source, read_now_ms() - MINUTE_MS)
}

/// Builds a visit as the extension, or for `xsocial` the window, sends it: `id`, of `url`, from
/// `source`, at `visited_at`, in milliseconds.
fn send_visit_at(id: &str, url: &str, source: &str, visited_at: i64) -> Value {
    let origin = if source == "xsocial" {
        json!("window")
    } else {
        Value::Null
    };
    json!({
        "id": id,
        "url": url,
        "source": source,
        "origin": origin,
        "visitedAt": visited_at,
    })
}

/// Each source is counted apart, a visit sent twice is counted once, only profiles weigh against
/// the limits, and a lead's profile is the same profile as any other.
fn records_each_source_apart_and_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({ "text": "https://www.linkedin.com/in/jane-doe" }),
    );
    assert_eq!(added.status, StatusCode::OK);
    let by = test.by(&jane);
    let sent_visits = json!([
        send_visit(
            "v1",
            "https://www.linkedin.com/in/Jane-Doe/details/",
            "xsocial"
        ),
        send_visit("v2", "https://www.linkedin.com/in/mo-salah", "own"),
        send_visit(
            "v3",
            "https://www.linkedin.com/search/results/people/?keywords=cto",
            "own"
        ),
        send_visit(
            "v4",
            "https://www.linkedin.com/feed/update/urn:li:activity:7514/",
            "xsocial"
        ),
        send_visit("v5", "https://example.com/in/mo-salah", "own"),
    ]);

    assert_eq!(
        by.record_visits(&org, sent_visits.clone()),
        4,
        "the page off LinkedIn is left out"
    );
    assert_eq!(
        by.record_visits(&org, sent_visits),
        0,
        "the same batch again"
    );

    let visits = by.read_visits(&org);
    assert_eq!(visits["profiles"]["day"], json!({ "xsocial": 1, "own": 1 }));
    assert_eq!(
        visits["profiles"]["month"],
        json!({ "xsocial": 1, "own": 1 })
    );
    assert_eq!(visits["plan"], Value::Null);
    assert_eq!(
        visits["limits"],
        json!({ "day": 60, "week": 300, "month": 1000 }),
        "free's"
    );
    assert_eq!(visits["levels"]["worst"], "calm");
    let kinds: Vec<(String, String)> = visits["byKind"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind_count| {
            (
                kind_count["source"].as_str().unwrap().to_string(),
                kind_count["kind"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("own".to_string(), "profile".to_string()),
            ("own".to_string(), "search".to_string()),
            ("xsocial".to_string(), "post".to_string()),
            ("xsocial".to_string(), "profile".to_string()),
        ]
    );
    let days = visits["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    let today = days.last().unwrap();
    assert_eq!(
        (today["xsocial"].clone(), today["own"].clone()),
        (json!(1), json!(1))
    );
}

/// A page the window opened in the browser is recorded twice, by the window as Xsocial's and by
/// the extension as the member's own as it loads; they are one view, kept as Xsocial's, whichever
/// arrives first. The same page viewed again minutes later is a view of its own.
fn merges_the_windows_open_with_its_load(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let opened_at = read_now_ms() - 10 * MINUTE_MS;
    let sara = "https://www.linkedin.com/in/sara-ali";
    let lina = "https://www.linkedin.com/in/lina-k";

    // The window's record first, then the extension's, 4 seconds later.
    assert_eq!(
        by.record_visits(
            &org,
            json!([send_visit_at("w1", sara, "xsocial", opened_at)])
        ),
        1
    );
    assert_eq!(
        by.record_visits(
            &org,
            json!([send_visit_at("e1", sara, "own", opened_at + 4_000)])
        ),
        0,
        "the window's open, loading"
    );
    assert_eq!(
        by.record_visits(
            &org,
            json!([send_visit_at("e2", sara, "own", opened_at + 5 * MINUTE_MS)])
        ),
        1,
        "sara viewed again"
    );
    // The extension's record first, then the window's.
    by.record_visits(
        &org,
        json!([send_visit_at("e3", lina, "own", opened_at + 3_000)]),
    );
    by.record_visits(
        &org,
        json!([send_visit_at("w2", lina, "xsocial", opened_at)]),
    );

    let visits = by.read_visits(&org);
    assert_eq!(visits["profiles"]["day"], json!({ "xsocial": 2, "own": 1 }));
}

/// With their browsing not counted, a member's own visits are left out, and Xsocial's still
/// count.
fn leaves_out_own_browsing_when_not_counted(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let changed = by.put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "countBrowsing": false }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["countBrowsing"], false);

    let recorded = by.record_visits(
        &org,
        json!([
            send_visit("v1", "https://www.linkedin.com/in/mo-salah", "own"),
            send_visit("v2", "https://www.linkedin.com/in/lina-k", "xsocial"),
        ]),
    );

    assert_eq!(recorded, 1);
    let visits = by.read_visits(&org);
    assert_eq!(visits["countBrowsing"], false);
    assert_eq!(visits["profiles"]["day"], json!({ "xsocial": 1, "own": 0 }));
}

/// A member is weighed against the limits the org set for their plan; only an admin sets them,
/// each a whole number from 1 or none.
fn weighs_a_member_against_their_plans_limits(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let limits_path = format!("/v1/orgs/{org}/visit-limits/premium");

    let set_limits = test
        .by(&jane)
        .put(&limits_path, json!({ "day": 2, "week": 10, "month": null }));
    assert_eq!(set_limits.status, StatusCode::OK, "{set_limits:?}");
    let premium = &set_limits.body["plans"][1];
    assert_eq!(premium["plan"], "premium");
    assert_eq!(premium["isSet"], true);
    assert_eq!(
        premium["limits"],
        json!({ "day": 2, "week": 10, "month": null })
    );
    assert_eq!(
        premium["start"],
        json!({ "day": 200, "week": 1000, "month": 3400 })
    );
    assert_eq!(
        set_limits.body["plans"][0]["isSet"], false,
        "free keeps its starting limits"
    );

    let chosen_plan = test.by(&omar).put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "linkedinPlan": "premium" }),
    );
    assert_eq!(chosen_plan.status, StatusCode::OK, "{chosen_plan:?}");
    test.by(&omar).record_visits(
        &org,
        json!([
            send_visit("o1", "https://www.linkedin.com/in/mo-salah", "xsocial"),
            send_visit("o2", "https://www.linkedin.com/in/lina-k", "own"),
        ]),
    );
    let visits = test.by(&omar).read_visits(&org);
    assert_eq!(visits["plan"], "premium");
    assert_eq!(
        visits["levels"],
        json!({ "day": "over", "week": "calm", "month": "calm", "worst": "over" }),
        "2 of 2 today, 2 of 10 this week, no monthly limit"
    );

    assert_eq!(
        test.by(&jane)
            .put(&limits_path, json!({ "day": 0, "week": 10, "month": null }))
            .status,
        StatusCode::BAD_REQUEST,
        "a limit of 0"
    );
    assert_eq!(
        test.by(&omar)
            .put(&limits_path, json!({ "day": 5, "week": 10, "month": null }))
            .status,
        StatusCode::FORBIDDEN,
        "omar isn't an admin"
    );
    assert_eq!(
        test.by(&jane)
            .put(
                &format!("/v1/orgs/{org}/visit-limits/enterprise"),
                json!({ "day": 5, "week": 10, "month": null })
            )
            .status,
        StatusCode::NOT_FOUND,
        "no such plan"
    );
}

/// An admin reads a member's counts, never the pages they viewed; a member can't read another's,
/// and no one outside the org reads any.
fn shows_an_admin_counts_but_no_pages(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    test.by(&omar).record_visits(
        &org,
        json!([send_visit(
            "o1",
            "https://www.linkedin.com/in/mo-salah",
            "own"
        )]),
    );

    let omars = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/members/{}/visits", omar.id));
    assert_eq!(omars.status, StatusCode::OK, "{omars:?}");
    assert_eq!(
        omars.body["profiles"]["day"],
        json!({ "xsocial": 0, "own": 1 })
    );
    assert!(
        !omars.body.to_string().contains("mo-salah"),
        "no page's address: {}",
        omars.body
    );

    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/members/{}/visits", jane.id))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/members/{}/visits", lina.id))
            .status,
        StatusCode::NOT_FOUND,
        "lina is no member"
    );
    assert_eq!(
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/me/visits"))
            .status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        36,
        &tests![
            records_each_source_apart_and_once,
            merges_the_windows_open_with_its_load,
            leaves_out_own_browsing_when_not_counted,
            weighs_a_member_against_their_plans_limits,
            shows_an_admin_counts_but_no_pages,
        ],
    );
}
