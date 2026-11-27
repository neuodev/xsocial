//! The visit routes (src/visits.rs), called over HTTP on the real build (packages/testing): the
//! LinkedIn pages a member's account viewed, recorded by the extension as Xsocial's or their own
//! and by the window as Xsocial's, counted against their LinkedIn plan's fixed limits.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::collected::{self, jane_collected};
use support::people::{As, Test, text};

const MINUTE_MS: i64 = 60_000;

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Visiting {
    fn record_visits(&self, org: &str, visits: Value) -> u64;
    fn read_visits(&self, org: &str) -> Value;
    fn find_activity_id(&self, org: &str, linkedin_id: &str) -> String;
    fn record_by_hand(&self, org: &str, activity: &str, made: Value);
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

    /// Finds the id of `org`'s activity of LinkedIn id `linkedin_id` ("p1"), in the feed.
    fn find_activity_id(&self, org: &str, linkedin_id: &str) -> String {
        let feed = self.get(&format!("/v1/orgs/{org}/feed"));
        let activity = feed.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .find(|activity| activity["url"] == json!(collected::url(linkedin_id)))
            .unwrap_or_else(|| panic!("{linkedin_id} in the feed"));
        text(&activity["id"])
    }

    /// Records `made` on `org`'s activity `activity`, now, as the user told it by hand.
    fn record_by_hand(&self, org: &str, activity: &str, made: Value) {
        let answer = self.post(
            &format!("/v1/orgs/{org}/activities/{activity}/engagements"),
            json!({ "made": made, "source": "manual" }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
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

/// A member is weighed against their plan's fixed limits, Free's before they pick one; no one,
/// not even an admin, sets them.
fn weighs_a_member_against_their_plans_limits(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);

    assert_eq!(
        by.read_visits(&org)["limits"],
        json!({ "day": 60, "week": 300, "month": 1000 }),
        "Free's, before a plan is picked"
    );

    let chosen_plan = by.put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "linkedinPlan": "premium" }),
    );
    assert_eq!(chosen_plan.status, StatusCode::OK, "{chosen_plan:?}");
    by.record_visits(
        &org,
        json!([
            send_visit("j1", "https://www.linkedin.com/in/mo-salah", "xsocial"),
            send_visit("j2", "https://www.linkedin.com/in/lina-k", "own"),
        ]),
    );
    let visits = by.read_visits(&org);
    assert_eq!(visits["plan"], "premium");
    assert_eq!(
        visits["limits"],
        json!({ "day": 200, "week": 1000, "month": 3400 })
    );
    assert_eq!(
        visits["levels"],
        json!({ "day": "calm", "week": "calm", "month": "calm", "worst": "calm" }),
        "2 of 200 today"
    );

    assert_eq!(
        by.put(
            &format!("/v1/orgs/{org}/visit-limits/premium"),
            json!({ "day": 5, "week": 10, "month": null })
        )
        .status,
        StatusCode::NOT_FOUND,
        "the limits are fixed: there is no route to set them"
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

/// The visits count the comments (replies too) and reactions the member made in each period: a
/// reaction taken back counts for nothing, and a repost isn't counted.
fn counts_the_comments_and_reactions_made(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let post = test.by(&jane).find_activity_id(&org, "p1");
    let comment = test.by(&jane).find_activity_id(&org, "c1");
    let untouched = test.by(&jane).read_visits(&org);

    // A like taken back, then a love: one reaction standing.
    let made_on_post = [
        json!({ "part": "reaction", "reaction": "like" }),
        json!({ "part": "unreaction" }),
        json!({ "part": "reaction", "reaction": "love" }),
        json!({ "part": "repost", "urn": null }),
        json!({ "part": "comment", "text": "Well said!", "urn": null }),
    ];
    for made in made_on_post {
        test.by(&jane).record_by_hand(&org, &post, made);
    }
    test.by(&jane).record_by_hand(
        &org,
        &comment,
        json!({ "part": "comment", "text": "Agreed.", "urn": null }),
    );
    let engaged = test.by(&jane).read_visits(&org);

    let none = json!({ "comments": 0, "reactions": 0 });
    assert_eq!(
        untouched["engagements"],
        json!({ "day": none, "week": none, "month": none })
    );
    let made = json!({ "comments": 2, "reactions": 1 });
    assert_eq!(
        engaged["engagements"],
        json!({ "day": made, "week": made, "month": made })
    );
}

fn main() {
    support::people::run(
        36,
        &tests![
            records_each_source_apart_and_once,
            merges_the_windows_open_with_its_load,
            weighs_a_member_against_their_plans_limits,
            shows_an_admin_counts_but_no_pages,
            counts_the_comments_and_reactions_made,
        ],
    );
}
