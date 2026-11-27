//! The analytics routes (src/analytics.rs), called over HTTP on the real build (packages/testing):
//! the facts the desktop's charts are counted from, and the research members record.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting. The activities `collected` makes are done at 2026-10-03 04:01 UTC
//! (1,791,000,060,000 ms), a day earlier west of UTC−4.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::collected::{activity, jane_collected, url};
use support::people::{As, Test, text};

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Facts {
    fn facts(&self, org: &str, view: &str, query: &str) -> Value;
    fn activity_id(&self, org: &str, id: &str) -> String;
    fn import_tables(&self, org: &str, tables: Vec<(&str, Vec<Value>)>);
}

impl Facts for As<'_> {
    fn facts(&self, org: &str, view: &str, query: &str) -> Value {
        let answer = self.get(&format!("/v1/orgs/{org}/analytics/{view}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// The id of `org`'s activity of LinkedIn id `id`, from the feed.
    fn activity_id(&self, org: &str, id: &str) -> String {
        let feed = self.get(&format!("/v1/orgs/{org}/feed"));
        let found = feed.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .find(|activity| activity["url"] == json!(url(id)))
            .unwrap_or_else(|| panic!("{id} in the feed"));
        text(&found["id"])
    }

    /// Imports `tables` into `org` as a desktop does (src/imports.rs): an import started, then
    /// each table's rows sent in turn, each landing whole (`last` naming its last row's id).
    fn import_tables(&self, org: &str, tables: Vec<(&str, Vec<Value>)>) {
        let started = self.post(
            &format!("/v1/orgs/{org}/imports"),
            json!({ "device": "Jane's Mac" }),
        );
        assert_eq!(started.status, StatusCode::OK, "{started:?}");
        let import = text(&started.body["id"]);
        for (table, rows) in tables {
            let last = rows.last().map(|row| text(&row["id"]));
            let landed = self.post(
                &format!("/v1/orgs/{org}/imports/{import}/rows"),
                json!({ "table": table, "last": last, "rows": rows }),
            );
            assert_eq!(landed.status, StatusCode::OK, "{table}: {landed:?}");
            assert_eq!(landed.body["skipped"], json!([]), "{table}: {landed:?}");
        }
    }
}

/// What became of each activity of one's own leads, and how each lead stands: proposals written,
/// a reaction made, an activity settled. Another member's leads are not theirs to count.
fn counts_what_became_of_ones_own_leads(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let comment = test.by(&jane).activity_id(&org, "c1");
    let liked = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/{post}/engagements"),
        json!({ "made": { "part": "reaction", "reaction": "like" }, "source": "manual" }),
    );
    assert_eq!(liked.status, StatusCode::OK);
    let settled = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/{comment}/settle"),
        json!({}),
    );
    assert_eq!(settled.status, StatusCode::OK);

    let facts = test.by(&jane).facts(&org, "engagement", "?since=0");

    let mut collected: Vec<String> = facts["collected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|activity| {
            format!(
                "{} engaged={} settled={}",
                activity["proposal"].as_str().unwrap_or("none"),
                activity["engaged"],
                activity["settled"]
            )
        })
        .collect();
    collected.sort();
    assert_eq!(
        collected,
        [
            "none engaged=false settled=false",
            "written engaged=false settled=true",
            "written engaged=true settled=false"
        ]
    );
    assert_eq!(facts["standings"].as_array().unwrap().len(), 1);
    let standing = &facts["standings"][0];
    assert_eq!(
        (
            &standing["active"],
            &standing["engaged"],
            &standing["commented"]
        ),
        (&json!(true), &json!(true), &json!(false))
    );

    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let theirs = test.by(&omar).facts(&org, "engagement", "?since=0");
    assert_eq!(
        theirs,
        json!({ "collected": [], "standings": [], "stageMoves": [] })
    );
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/analytics/engagement"))
            .status,
        StatusCode::BAD_REQUEST,
        "no `since`"
    );
}

/// What checking each lead cost each day, and what it brought: its posts and comments, and its
/// replies to a member's comment, each day in the caller's time zone.
fn counts_costs_per_lead_per_day(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let mut post = activity("p1");
    post["externalId"] = json!("7001");
    post["url"] = json!(url("7001"));
    test.by(&jane)
        .scraped_items(&org, &lead, vec![post, activity("c1")]);
    let made = test.by(&jane).post(
        &format!("/v1/orgs/{org}/engaged"),
        json!({ "kind": "post", "linkedinId": "7001",
                "made": { "part": "comment", "text": "Well said!",
                          "urn": "urn:li:comment:(activity:7001,9001)" } }),
    );
    assert_eq!(made.status, StatusCode::OK);
    let replied = test.by(&jane).post(
        &format!("/v1/orgs/{org}/responses"),
        json!({
            "commentUrn": "urn:li:comment:(activity:7001,9001)",
            "response": { "part": "reply", "text": "Thanks!", "urn": "urn:li:comment:(activity:7001,9002)" },
            "by": { "name": "Jane Doe", "url": "https://www.linkedin.com/in/jane-doe" },
            "madeAt": 1_791_000_060_000_i64,
        }),
    );
    assert_eq!(replied.status, StatusCode::OK);

    let utc = test.by(&jane).facts(&org, "costs", "?since=0");
    let charge = &utc["charges"][0];
    assert_eq!(utc["charges"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&charge["leadId"], &charge["usd"], &charge["checks"]),
        (&json!(lead), &json!(0.001), &json!(1))
    );
    let cost = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{lead}/cost"));
    assert_eq!(cost.body, json!({ "usd": 0.001, "checks": 1 }));
    assert_eq!(
        utc["posted"],
        json!([{ "leadId": lead, "day": "2026-10-03", "count": 2 }])
    );
    assert_eq!(
        utc["responded"],
        json!([{ "leadId": lead, "day": "2026-10-03", "count": 1 }])
    );
    // Twelve hours west of UTC, 04:01 is the day before.
    let west = test.by(&jane).facts(&org, "costs", "?since=0&offset=-720");
    assert_eq!(west["posted"][0]["day"], "2026-10-02");

    for refused in ["?since=0&offset=900", "?since=0&offset=x", "?since=-1"] {
        assert_eq!(
            test.by(&jane)
                .get(&format!("/v1/orgs/{org}/analytics/costs{refused}"))
                .status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }
}

/// When the imported run below ran: 2026-09-21 13:46:40 UTC.
const IMPORTED_AT: i64 = 1_790_000_000_000;

/// A run from before each scrape was charged on its own (imported from a desktop): Apify's
/// charge for each of its sources, in `usage`, is split evenly among the checks of that source,
/// and a source whose charge isn't known is left out.
///
/// | source   | charge  | checks          | each lead's share   |
/// | -------- | ------- | --------------- | ------------------- |
/// | posts    | $0.004  | Jane, Omar      | $0.004 / 2 = $0.002 |
/// | comments | unknown | Jane            | left out            |
fn shares_an_imported_runs_charge_among_its_checks(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = |name: &str| format!("{name}-{}", test.n);
    let lead = |name: &str| {
        json!({ "id": id(name), "linkedinUrl": format!("https://www.linkedin.com/in/{}", id(name)),
                "name": name, "createdAt": IMPORTED_AT })
    };
    let scrape = |name: &str, source: &str| {
        json!({ "id": id(&format!("{name}-{source}")), "runId": id("run"), "leadId": id(name),
                "source": source, "status": "succeeded", "found": 0, "added": 0,
                "startedAt": IMPORTED_AT, "finishedAt": IMPORTED_AT + 1_000 })
    };
    let usage = |source: &str, cost: Value| {
        json!({ "id": id(&format!("usage-{source}")), "runId": id("run"), "source": source,
                "leads": 2, "active": 0, "budget": 10, "returned": 0, "costUsd": cost,
                "createdAt": IMPORTED_AT })
    };
    let tables = vec![
        ("leads", vec![lead("jane"), lead("omar")]),
        (
            "runs",
            vec![
                json!({ "id": id("run"), "trigger": "manual", "status": "succeeded",
                         "startedAt": IMPORTED_AT, "finishedAt": IMPORTED_AT + 60_000 }),
            ],
        ),
        (
            "scrapes",
            vec![
                scrape("jane", "posts"),
                scrape("omar", "posts"),
                scrape("jane", "comments"),
            ],
        ),
        (
            "usage",
            vec![usage("posts", json!(0.004)), usage("comments", Value::Null)],
        ),
    ];
    test.by(&jane).import_tables(&org, tables);

    let facts = test.by(&jane).facts(&org, "costs", "?since=0");

    let day = "2026-09-21";
    assert_eq!(
        facts["charges"],
        json!([
            { "leadId": id("jane"), "day": day, "usd": 0.002, "checks": 1 },
            { "leadId": id("omar"), "day": day, "usd": 0.002, "checks": 1 },
        ])
    );
    // One lead's cost, as its profile reads it: the same share, its comments left out.
    let cost = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{}/cost", id("jane")));
    assert_eq!(cost.status, StatusCode::OK, "{cost:?}");
    assert_eq!(cost.body, json!({ "usd": 0.002, "checks": 1 }));
    let unknown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/nobody/cost"));
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

/// How far the run budget went: a run's plan by tier, its checks counted by tier and source, and
/// each stage's leads with how many of them were checked.
fn counts_coverage_by_tier_and_stage(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let tiers = json!({ "fresh": 1, "active": 0, "quiet": 0, "dormant": 0 });
    let run = test.by(&jane).post(
        &format!("/v1/orgs/{org}/runs"),
        json!({ "planned": 1, "plannedTiers": tiers }),
    );
    let run = text(&run.body["id"]);
    let scrape = test.by(&jane).post(
        &format!("/v1/orgs/{org}/runs/{run}/scrapes"),
        json!({ "leadId": lead, "source": "posts", "tier": "fresh" }),
    );
    let scrape = text(&scrape.body["id"]);
    let results = test.by(&jane).post(
        &format!("/v1/orgs/{org}/scrapes/{scrape}/results"),
        json!({ "costUsd": 0.002, "activities": [] }),
    );
    assert_eq!(results.status, StatusCode::OK);

    let facts = test.by(&jane).facts(&org, "coverage", "?since=0");

    assert_eq!(facts["runBudgetCents"], 100);
    assert_eq!(facts["runs"][0]["plannedTiers"], tiers);
    assert_eq!(
        facts["checks"],
        json!([{ "runId": run, "tier": "fresh", "source": "posts", "scrapes": 1, "leads": 1,
                 "charged": 1, "costUsd": 0.002 }])
    );
    // The lead was given its first stage as it was added, then checked once.
    assert_eq!(
        facts["stages"],
        json!([{ "stage": "new", "leads": 1, "checked": 1 }])
    );
}

/// What each run spent, and the research members ran, which they record as it ends.
fn counts_usage_and_records_research(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let research = |body: Value| {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/researches"), body)
    };

    let recorded = research(json!({
        "profileUrl": "linkedin.com/in/omar-k", "details": true, "posts": 10, "comments": 0,
        "returned": 7, "costUsd": 0.018,
    }));
    assert_eq!(recorded.status, StatusCode::CREATED, "{recorded:?}");
    assert_eq!(
        recorded.body["profileUrl"],
        "https://www.linkedin.com/in/omar-k"
    );
    for refused in [
        json!({ "profileUrl": "https://example.com", "details": true, "posts": 0, "comments": 0, "returned": 0 }),
        json!({ "profileUrl": "linkedin.com/in/omar-k", "details": false, "posts": 0, "comments": 0, "returned": 0 }),
        json!({ "profileUrl": "linkedin.com/in/omar-k", "details": true, "posts": 0, "comments": 0, "returned": 0, "costUsd": -1 }),
    ] {
        assert_eq!(
            research(refused.clone()).status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }

    let facts = test.by(&jane).facts(&org, "usage", "?since=0");
    assert_eq!(facts["runBudgetCents"], 100);
    let runs = facts["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["spentUsd"], 0.001);
    assert_eq!(runs[0]["startedBy"], json!(jane.id));
    assert_eq!(facts["researches"][0]["memberId"], json!(jane.id));
    assert_eq!(facts["researches"][0]["returned"], 7);

    let lina = test.person("lina");
    for view in ["engagement", "costs", "coverage", "usage"] {
        assert_eq!(
            test.by(&lina)
                .get(&format!("/v1/orgs/{org}/analytics/{view}?since=0"))
                .status,
            StatusCode::NOT_FOUND,
            "{view}"
        );
    }
}

fn main() {
    support::people::run(
        10,
        &tests![
            counts_what_became_of_ones_own_leads,
            counts_costs_per_lead_per_day,
            shares_an_imported_runs_charge_among_its_checks,
            counts_coverage_by_tier_and_stage,
            counts_usage_and_records_research,
        ],
    );
}
