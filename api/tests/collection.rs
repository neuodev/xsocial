//! The collection routes (src/collection.rs), called over HTTP on the real build
//! (packages/testing): a run from start to finish as a desktop makes it, what its scrapes store, who
//! may report into it, and every refusal.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use support::people::{As, Test, text};

const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Collecting {
    fn lead(&self, org: &str) -> String;
    fn run(&self, org: &str, body: Value) -> String;
    fn scrape(&self, org: &str, run: &str, lead: &str, source: &str) -> String;
    fn results(&self, org: &str, scrape: &str, body: Value) -> Value;
    fn finish(&self, org: &str, run: &str) -> Value;
    fn activities(&self, org: &str, lead: &str) -> Vec<Value>;
}

impl Collecting for As<'_> {
    /// Adds Jane Doe to `org`'s leads, and her id.
    fn lead(&self, org: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/leads"),
            json!({ "text": JANE_DOE }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        text(&answer.body["leads"][0]["id"])
    }

    /// Starts a run in `org` (`body`), and its id.
    fn run(&self, org: &str, body: Value) -> String {
        let answer = self.post(&format!("/v1/orgs/{org}/runs"), body);
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Starts a scrape of `lead`'s `source` in `run`, and its id.
    fn scrape(&self, org: &str, run: &str, lead: &str, source: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/runs/{run}/scrapes"),
            json!({ "leadId": lead, "source": source, "tier": "fresh" }),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Reports what `scrape` found, and the scrape as it stands.
    fn results(&self, org: &str, scrape: &str, body: Value) -> Value {
        let answer = self.post(&format!("/v1/orgs/{org}/scrapes/{scrape}/results"), body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// Ends `run`, and the run as it ended.
    fn finish(&self, org: &str, run: &str) -> Value {
        let answer = self.post(&format!("/v1/orgs/{org}/runs/{run}/finish"), json!({}));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// `lead`'s activities, the latest stored first.
    fn activities(&self, org: &str, lead: &str) -> Vec<Value> {
        let answer = self.get(&format!("/v1/orgs/{org}/leads/{lead}/activities"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["activities"]
            .as_array()
            .expect("a list of activities")
            .clone()
    }
}

/// A post of Jane's, LinkedIn's id `id`, with its counts.
fn post(id: &str, reactions: i64) -> Value {
    json!({
        "kind": "post",
        "externalId": id,
        "url": format!("https://www.linkedin.com/feed/update/urn:li:activity:{id}"),
        "text": "We're hiring!",
        "occurredAt": 1_791_000_000_000_i64,
        "engagement": {
            "reactions": reactions, "comments": 2, "shares": 1,
            "kinds": [{ "reaction": "like", "count": reactions }],
        },
        "raw": { "id": id, "shareUrn": format!("urn:li:share:{id}9"), "engagement": { "id": id } },
    })
}

/// A comment of Jane's on someone's post.
fn comment(id: &str) -> Value {
    json!({
        "kind": "comment",
        "externalId": id,
        "url": format!("https://www.linkedin.com/feed/update/urn:li:comment:{id}"),
        "text": "Congrats!",
        "occurredAt": 1_791_000_000_000_i64,
        "target": { "url": "https://www.linkedin.com/feed/update/urn:li:activity:9",
                    "author": "Omar K" },
        "raw": { "id": id },
    })
}

/// A whole run with one desktop: plan, start, check a lead's posts and comments, finish.
fn runs_a_run_from_start_to_finish(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);

    let candidates = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/runs/candidates"))
        .body;
    assert_eq!(candidates["leads"][0]["leadId"], json!(lead));
    assert_eq!(candidates["leads"][0]["checkedAt"], Value::Null);
    assert_eq!(candidates["leads"][0]["lookedUp"], false);

    let tiers = json!({ "fresh": 1, "active": 0, "quiet": 0, "dormant": 0 });
    let run = test
        .by(&jane)
        .run(&org, json!({ "planned": 1, "plannedTiers": tiers }));
    let posts = test.by(&jane).scrape(&org, &run, &lead, "posts");
    let apify = test.by(&jane).post(
        &format!("/v1/orgs/{org}/scrapes/{posts}/apify"),
        json!({ "apifyRunId": "apify-1" }),
    );
    assert_eq!(apify.status, StatusCode::NO_CONTENT);
    let scraped = test.by(&jane).results(
        &org,
        &posts,
        json!({
            "costUsd": 0.0041,
            "lookedUp": true,
            "lead": { "name": "Jane Doe", "headline": " CTO at Acme ", "pictureUrl": "" },
            "activities": [post("1", 5), post("2", 0)],
        }),
    );
    let comments = test.by(&jane).scrape(&org, &run, &lead, "comments");
    test.by(&jane).results(
        &org,
        &comments,
        json!({ "costUsd": 0.001, "activities": [comment("3")] }),
    );
    let finished = test.by(&jane).finish(&org, &run);

    assert_eq!(
        (&scraped["status"], &scraped["found"], &scraped["added"]),
        (&json!("succeeded"), &json!(2), &json!(2))
    );
    assert_eq!(scraped["apifyRunId"], "apify-1");
    assert_eq!(finished["status"], "succeeded");
    assert_eq!(finished["plannedTiers"], tiers);
    let activities = test.by(&jane).activities(&org, &lead);
    assert_eq!(activities.len(), 3);
    let first = activities
        .iter()
        .find(|activity| activity["kind"] == "post" && activity["text"] == "We're hiring!")
        .expect("a post");
    assert!(first["engagement"]["kinds"].is_array());
    let found_comment = activities
        .iter()
        .find(|activity| activity["kind"] == "comment")
        .expect("the comment");
    assert_eq!(found_comment["target"]["author"], "Omar K");

    let lead_now = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{lead}"))
        .body;
    assert_eq!(
        (
            &lead_now["name"],
            &lead_now["headline"],
            &lead_now["pictureUrl"]
        ),
        (&json!("Jane Doe"), &json!("CTO at Acme"), &Value::Null)
    );
    let candidates = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/runs/candidates"))
        .body;
    assert_ne!(candidates["leads"][0]["checkedAt"], Value::Null);
    assert_eq!(candidates["leads"][0]["lookedUp"], true);
    let runs = test.by(&jane).get(&format!("/v1/orgs/{org}/runs")).body;
    assert_eq!(runs["runs"][0]["id"], json!(run));
    let scrapes = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/runs/{run}/scrapes"))
        .body;
    assert_eq!(scrapes["scrapes"].as_array().map(Vec::len), Some(2));
}

fn stores_an_activity_once_and_refreshes_its_counts(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let check = |reactions: i64| {
        let run = test.by(&jane).run(&org, json!({}));
        let scrape = test.by(&jane).scrape(&org, &run, &lead, "posts");
        let scraped = test.by(&jane).results(
            &org,
            &scrape,
            json!({ "costUsd": 0.002, "activities": [post("1", reactions), post("1", 99)] }),
        );
        test.by(&jane).finish(&org, &run);
        scraped
    };

    let first = check(5);
    let again = check(12);

    assert_eq!((&first["found"], &first["added"]), (&json!(1), &json!(1)));
    assert_eq!((&again["found"], &again["added"]), (&json!(1), &json!(0)));
    let activities = test.by(&jane).activities(&org, &lead);
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0]["engagement"]["reactions"], 12);
    assert_eq!(
        activities[0]["engagement"]["kinds"],
        json!([{ "reaction": "like", "count": 12 }])
    );
}

fn runs_one_run_of_an_org_at_a_time(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    let run = test.by(&jane).run(&org, json!({}));

    let again = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/runs"), json!({}));
    let theirs = test
        .by(&omar)
        .post(&format!("/v1/orgs/{org}/runs"), json!({}));

    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.error(), "A run is under way already.");
    assert_eq!(theirs.status, StatusCode::CONFLICT);
    test.by(&jane).finish(&org, &run);
    test.by(&omar).run(&org, json!({}));
}

fn runs_a_slot_only_while_it_is_due(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let slot = json!({ "slot": "2026-10-22T08:00" });

    let run = test.by(&jane).run(&org, slot.clone());
    let scrape = test.by(&jane).scrape(&org, &run, &lead, "posts");
    test.by(&jane).post(
        &format!("/v1/orgs/{org}/scrapes/{scrape}/fail"),
        json!({ "error": "Apify failed: 502", "costUsd": 0.00205 }),
    );
    let failed = test.by(&jane).finish(&org, &run);
    let soon = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/runs"), slot.clone());

    assert_eq!(
        (&failed["status"], &failed["trigger"], &failed["slot"]),
        (
            &json!("failed"),
            &json!("scheduled"),
            &json!("2026-10-22T08:00")
        )
    );
    assert_eq!(
        soon.status,
        StatusCode::CONFLICT,
        "tried less than 15 minutes ago"
    );
    assert_eq!(soon.error(), "This slot isn't due.");
    let other_slot = test
        .by(&jane)
        .run(&org, json!({ "slot": "2026-10-22T13:00" }));
    let finished = test.by(&jane).finish(&org, &other_slot);
    assert_eq!(finished["status"], "succeeded", "no scrape failed");
    let done = test.by(&jane).post(
        &format!("/v1/orgs/{org}/runs"),
        json!({ "slot": "2026-10-22T13:00" }),
    );
    assert_eq!(done.status, StatusCode::CONFLICT, "succeeded already");
    let bad = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/runs"), json!({ "slot": "8am" }));
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

fn ends_a_run_partial_and_fails_what_is_left(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let omar = text(
        &test
            .by(&jane)
            .post(
                &format!("/v1/orgs/{org}/leads"),
                json!({ "text": "linkedin.com/in/omar-k" }),
            )
            .body["leads"][0]["id"],
    );
    let run = test.by(&jane).run(&org, json!({}));
    let posts = test.by(&jane).scrape(&org, &run, &lead, "posts");
    let comments = test.by(&jane).scrape(&org, &run, &lead, "comments");
    let left = test.by(&jane).scrape(&org, &run, &omar, "posts");

    test.by(&jane)
        .results(&org, &posts, json!({ "costUsd": 0, "activities": [] }));
    let failed = test.by(&jane).post(
        &format!("/v1/orgs/{org}/scrapes/{comments}/fail"),
        json!({ "error": "  Apify failed  " }),
    );
    let finished = test.by(&jane).finish(&org, &run);

    assert_eq!(failed.body["error"], "Apify failed");
    assert_eq!(finished["status"], "partial");
    let scrapes = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/runs/{run}/scrapes"))
        .body;
    let cut = scrapes["scrapes"]
        .as_array()
        .expect("scrapes")
        .iter()
        .find(|scrape| scrape["id"] == json!(left))
        .expect("the scrape left running")
        .clone();
    assert_eq!(cut["status"], "failed");
    assert_eq!(cut["error"], "interrupted: the run ended first");
    let late = test.by(&jane).post(
        &format!("/v1/orgs/{org}/scrapes/{posts}/results"),
        json!({ "costUsd": 0, "activities": [] }),
    );
    assert_eq!(late.status, StatusCode::CONFLICT, "it ended already");
    let again = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/runs/{run}/finish"), json!({}));
    assert_eq!(again.status, StatusCode::CONFLICT);
}

// Its desktop holds a run between its reports while it is under way; once it ended, a hold is
// refused, which stops the desktop.
fn holds_a_run_only_while_it_is_under_way(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let run = test.by(&jane).run(&org, json!({}));
    let hold = || {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/runs/{run}/lease"), json!({}))
    };

    let held = hold();
    test.by(&jane).finish(&org, &run);
    let late = hold();

    assert_eq!(held.status, StatusCode::OK, "{held:?}");
    assert_eq!(held.body["status"], "running");
    assert!(
        held.body["heardAt"].as_i64() >= held.body["startedAt"].as_i64(),
        "{held:?}"
    );
    assert_eq!(late.status, StatusCode::CONFLICT, "{late:?}");
}

// Only its member's desktop reports into a run; another member may only look at it, while an
// admin may also end it, as one stuck on a computer that quit.
fn keeps_a_run_to_the_member_who_started_it(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    let code = test.by(&jane).invite(&org, &test.email("lina"), "admin");
    test.by(&lina).join(&code);
    let lead = test.by(&jane).lead(&org);
    let run = test.by(&jane).run(&org, json!({}));
    let scrape = test.by(&jane).scrape(&org, &run, &lead, "posts");

    let calls = [
        (
            format!("/v1/orgs/{org}/runs/{run}/scrapes"),
            json!({ "leadId": lead, "source": "comments" }),
        ),
        (
            format!("/v1/orgs/{org}/scrapes/{scrape}/results"),
            json!({ "costUsd": 0, "activities": [] }),
        ),
        (
            format!("/v1/orgs/{org}/scrapes/{scrape}/fail"),
            json!({ "error": "x" }),
        ),
        (format!("/v1/orgs/{org}/runs/{run}/finish"), json!({})),
        (format!("/v1/orgs/{org}/runs/{run}/lease"), json!({})),
    ];
    for (path, body) in calls {
        let answer = test.by(&omar).post(&path, body);
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path}");
    }
    let seen = test.by(&omar).get(&format!("/v1/orgs/{org}/runs/{run}"));
    assert_eq!(seen.status, StatusCode::OK, "any member sees it");

    let ended = test
        .by(&lina)
        .post(&format!("/v1/orgs/{org}/runs/{run}/finish"), json!({}));
    assert_eq!(ended.status, StatusCode::OK, "an admin ends it: {ended:?}");
    assert_eq!(ended.body["status"], "failed", "its one scrape cut off");
    let held = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/runs/{run}/lease"), json!({}));
    assert_eq!(held.status, StatusCode::CONFLICT, "its desktop stops");
}

fn refuses_what_a_scrape_cant_report(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let run = test.by(&jane).run(&org, json!({}));
    let scrape = test.by(&jane).scrape(&org, &run, &lead, "posts");
    let path = format!("/v1/orgs/{org}/scrapes/{scrape}/results");

    let no_post = json!({ "kind": "comment", "externalId": "1", "url": "https://x", "raw": {} });
    let no_target = test
        .by(&jane)
        .post(&path, json!({ "costUsd": 0, "activities": [no_post] }));
    let negative = test
        .by(&jane)
        .post(&path, json!({ "costUsd": -1, "activities": [] }));
    let twice = test.by(&jane).post(
        &format!("/v1/orgs/{org}/runs/{run}/scrapes"),
        json!({ "leadId": lead, "source": "posts" }),
    );
    let nobody = test.by(&jane).post(
        &format!("/v1/orgs/{org}/runs/{run}/scrapes"),
        json!({ "leadId": "nobody", "source": "posts" }),
    );

    assert_eq!(no_target.status, StatusCode::BAD_REQUEST);
    assert_eq!(negative.status, StatusCode::BAD_REQUEST);
    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(nobody.status, StatusCode::NOT_FOUND);
    assert!(
        test.by(&jane).activities(&org, &lead).is_empty(),
        "nothing stored"
    );
}

fn hides_an_orgs_runs_from_those_outside_it(test: &Test) {
    let (jane, lina) = (test.person("jane"), test.person("lina"));
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let run = test.by(&jane).run(&org, json!({}));
    let scrape = test.by(&jane).scrape(&org, &run, &lead, "posts");
    let calls = [
        (Method::GET, format!("/v1/orgs/{org}/runs")),
        (Method::POST, format!("/v1/orgs/{org}/runs")),
        (Method::GET, format!("/v1/orgs/{org}/runs/candidates")),
        (Method::GET, format!("/v1/orgs/{org}/runs/{run}")),
        (Method::POST, format!("/v1/orgs/{org}/runs/{run}/finish")),
        (Method::GET, format!("/v1/orgs/{org}/runs/{run}/scrapes")),
        (
            Method::POST,
            format!("/v1/orgs/{org}/scrapes/{scrape}/results"),
        ),
        (
            Method::GET,
            format!("/v1/orgs/{org}/leads/{lead}/activities"),
        ),
    ];

    for (method, path) in calls {
        let outside = test.call(method.clone(), &path, Some(&lina.token), Some(json!({})));
        let signed_out = test.call(method.clone(), &path, None, Some(json!({})));
        assert_eq!(outside.status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(
            signed_out.status,
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }
}

fn main() {
    support::people::run(
        3,
        &tests![
            runs_a_run_from_start_to_finish,
            stores_an_activity_once_and_refreshes_its_counts,
            runs_one_run_of_an_org_at_a_time,
            runs_a_slot_only_while_it_is_due,
            ends_a_run_partial_and_fails_what_is_left,
            holds_a_run_only_while_it_is_under_way,
            keeps_a_run_to_the_member_who_started_it,
            refuses_what_a_scrape_cant_report,
            hides_an_orgs_runs_from_those_outside_it,
        ],
    );
}
