//! The settings routes (src/settings.rs), called over HTTP on the real build (packages/testing): an
//! org's settings and secrets, which its admins change, and each member's own.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test};

const TOKEN: &str = "apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6";

/// Jane, admin of her org, and Omar, a member of it.
fn jane_and_omar(test: &Test) -> (Person, Person, String) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (jane, omar, org)
}

/// A new org's settings are their defaults; its admins change them, a change naming only what it
/// changes; a member reads them but changes none.
fn changes_an_orgs_settings_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/settings");

    let fresh = test.by(&omar).get(&path);
    assert_eq!(fresh.status, StatusCode::OK);
    assert_eq!(
        fresh.body,
        json!({
            "runBudgetCents": 100, "postsPerLead": 2, "collectComments": false, "autoRunSince": 0,
            "importance": { "high": null, "medium": null, "low": null },
            "defaultOwnerId": null, "mockPublora": false,
            "stageRule": {
                "warm": { "windowDays": 30, "signals": 2, "comments": 3 },
                "cold": { "comments": 5, "silenceDays": 45 },
                "inviteDays": 30,
            },
            "secrets": { "apifyToken": null, "publoraKey": null, "githubToken": null },
        })
    );

    let changed = test.by(&jane).put(
        &path,
        json!({
            "runBudgetCents": 350,
            "postsPerLead": 5,
            "collectComments": true,
            "importance": { "high": " A lead's launch. ", "medium": "  ", "low": "Job posts." },
        }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["runBudgetCents"], 350);
    assert_eq!(changed.body["postsPerLead"], 5);
    assert_eq!(
        changed.body["importance"],
        json!({ "high": "A lead's launch.", "medium": null, "low": "Job posts." })
    );
    let off = test.by(&jane).put(&path, json!({ "autoRun": false }));
    assert_eq!(off.body["autoRunSince"], Value::Null);
    assert_eq!(off.body["runBudgetCents"], 350, "the rest as it was");
    let on = test.by(&jane).put(&path, json!({ "autoRun": true }));
    assert!(on.body["autoRunSince"].as_i64().unwrap() > 0, "as of now");

    for refused in [
        json!({ "runBudgetCents": 9 }),
        json!({ "runBudgetCents": 5001 }),
        json!({ "postsPerLead": 0 }),
        json!({ "postsPerLead": 31 }),
        json!({ "importance": { "high": "a".repeat(1001), "medium": null, "low": null } }),
        json!({ "timeZone": "Africa/Cairo" }),
    ] {
        let answer = test.by(&jane).put(&path, refused.clone());
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }
    assert_eq!(
        test.by(&jane)
            .put(&path, json!({ "runBudgetCents": 9 }))
            .error(),
        "The run budget is at least $0.10 a run."
    );
    assert_eq!(
        test.by(&omar)
            .put(&path, json!({ "collectComments": false }))
            .status,
        StatusCode::FORBIDDEN
    );
}

/// An admin sets the org's secrets, shown only by their hints; a member's desktop reads the whole
/// Apify token, never the Publora key; a new Publora key keeps each member's identity, one of the
/// org's accounts whichever key reaches it.
fn keeps_an_orgs_secrets_sealed(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let secret = |name: &str| format!("/v1/orgs/{org}/secrets/{name}");

    assert_eq!(
        test.by(&omar).get(&secret("apify-token")).status,
        StatusCode::NOT_FOUND,
        "none set yet"
    );
    let set = test.by(&jane).put(
        &secret("apify-token"),
        json!({ "value": format!("  {TOKEN} ") }),
    );
    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    assert_eq!(set.body, json!({ "hint": "apify_api_4b…NoP6" }));
    let settings = test.by(&omar).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(
        settings.body["secrets"],
        json!({ "apifyToken": "apify_api_4b…NoP6", "publoraKey": null, "githubToken": null })
    );
    let revealed = test.by(&omar).get(&secret("apify-token"));
    assert_eq!(revealed.body, json!({ "token": TOKEN }));

    let platform = test.by(&omar).put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "publoraPlatform": "linkedin-Tz9W5i6ZYG" }),
    );
    assert_eq!(platform.body["publoraPlatform"], "linkedin-Tz9W5i6ZYG");
    let publora = test
        .by(&jane)
        .put(&secret("publora-key"), json!({ "value": "sk_publora_1" }));
    assert_eq!(publora.body, json!({ "hint": "…ra_1" }));
    assert_eq!(
        test.by(&omar).get(&secret("publora-key")).status,
        StatusCode::FORBIDDEN
    );
    let kept_identity = test.by(&omar).get(&format!("/v1/orgs/{org}/me/settings"));
    assert_eq!(kept_identity.body["publoraPlatform"], "linkedin-Tz9W5i6ZYG");

    for (name, value) in [
        ("apify-token", json!("https://www.linkedin.com/in/jane-doe")),
        ("apify-token", json!("   ")),
        ("apify-token", json!("a".repeat(501))),
    ] {
        let answer = test.by(&jane).put(&secret(name), json!({ "value": value }));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{value}");
    }
    assert_eq!(
        test.by(&jane)
            .put(&secret("stripe-key"), json!({ "value": "sk" }))
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&omar)
            .put(&secret("apify-token"), json!({ "value": TOKEN }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&omar).delete(&secret("apify-token")).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&jane).delete(&secret("apify-token")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&omar).get(&secret("apify-token")).status,
        StatusCode::NOT_FOUND
    );
}

/// Each member changes their own settings in an org, which no one else reads; a nullable one
/// given as null is cleared.
fn changes_a_members_own_settings(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/me/settings");

    // A member's settings before they change any: the defaults, no LinkedIn plan picked yet
    // (weighed as Free, docs/visits.md), with the pace LinkedIn's limits have set as it stands
    // now (core's `limits::PaceNow`), at its default while nothing was refused: 10 to 20 minutes
    // between engagements, no cap a day, no pause, no strike.
    let fresh = test.by(&omar).get(&path);
    assert_eq!(
        fresh.body,
        json!({
            "instructions": null, "model": "claude-sonnet-5-5", "effort": "high",
            "dailyLimit": null, "autoReact": false, "autoRepost": false, "scheduling": true,
            "advanced": false, "publoraPlatform": null, "timeZone": "UTC", "folders": [],
            "linkedinPlan": null,
            "pace": {
                "pausedUntil": null, "minGapMinutes": 10, "maxGapMinutes": 20,
                "mostADay": null, "strikes": 0,
            },
        })
    );
    let changed = test.by(&omar).put(
        &path,
        json!({
            "instructions": "  Write as me.  ",
            "model": "claude-opus-5-5",
            "effort": "max",
            "dailyLimit": 3,
            "autoReact": true,
            "scheduling": false,
            "timeZone": "Africa/Cairo",
        }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["instructions"], "Write as me.");
    assert_eq!(changed.body["dailyLimit"], 3);
    assert_eq!(changed.body["timeZone"], "Africa/Cairo");
    let lifted = test
        .by(&omar)
        .put(&path, json!({ "dailyLimit": null, "instructions": " " }));
    assert_eq!(
        (&lifted.body["dailyLimit"], &lifted.body["instructions"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        lifted.body["model"], "claude-opus-5-5",
        "the rest as it was"
    );
    assert_eq!(
        test.by(&jane).get(&path).body["model"],
        "claude-sonnet-5-5",
        "jane's own"
    );

    // Their folders, a path on each of their devices, replaced all at once and kept in order;
    // `[]` for none.
    let folders = json!([
        "/Users/omar/Notes",
        r"C:\Users\omar\Bio",
        r"\\nas\team\Talks"
    ]);
    let kept = test.by(&omar).put(&path, json!({ "folders": folders }));
    assert_eq!(kept.status, StatusCode::OK, "{kept:?}");
    assert_eq!(test.by(&omar).get(&path).body["folders"], folders);
    assert_eq!(
        test.by(&jane).get(&path).body["folders"],
        json!([]),
        "jane's own"
    );
    let cleared = test.by(&omar).put(&path, json!({ "folders": [] }));
    assert_eq!(cleared.body["folders"], json!([]));

    for refused in [
        json!({ "folders": ["Notes"] }),
        json!({ "folders": [r"\\?\C:\Users\omar\Notes"] }),
        json!({ "folders": ["/Notes", "/Notes"] }),
        json!({ "folders": "/Notes" }),
        json!({ "dailyLimit": 0 }),
        json!({ "dailyLimit": 51 }),
        json!({ "model": "sonnet" }),
        json!({ "instructions": "a".repeat(10_001) }),
        json!({ "timeZone": "africa/cairo" }),
        json!({ "timeZone": "Mars/Olympus" }),
    ] {
        let answer = test.by(&omar).put(&path, refused.clone());
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }

    let lina = test.person("lina");
    for answer in [
        test.by(&lina).get(&path),
        test.by(&lina).get(&format!("/v1/orgs/{org}/settings")),
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/secrets/apify-token")),
    ] {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

fn main() {
    support::people::run(
        9,
        &tests![
            changes_an_orgs_settings_by_its_admins,
            keeps_an_orgs_secrets_sealed,
            changes_a_members_own_settings,
        ],
    );
}
