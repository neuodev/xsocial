//! Boosts (src/boosts.rs), over HTTP on the real build (packages/testing), against the stand-in
//! Publora (packages/testing/src/publora.rs): a publication scheduled plans its advocates' parts
//! on each of its LinkedIn posts, the org's or a member's own; they move as it is rescheduled,
//! and are cancelled as it goes back to a draft or is deleted.
//!
//! The stand-in reaches Jane on LinkedIn and X with every key, and Tom too with a key holding
//! "agency". Each test makes its own people and orgs (packages/testing/src/people.rs), and its
//! own key, so the tests run at once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test, text};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Now, in milliseconds since the epoch.
fn now() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970");
    i64::try_from(since.as_millis()).expect("now fits in an i64")
}

/// Jane's org, its agency key reaching Jane's and Tom's LinkedIn accounts, both chosen as
/// advocates, Tom's opted out of reposts; Jane, the org, and each advocate's id by Publora's id.
fn acme_with_advocates(test: &Test, key: &str) -> (Person, String, Value) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let added_key = test.by(&jane).post(
        &format!("/v1/orgs/{org}/publora/keys"),
        json!({ "name": "Agency", "key": key }),
    );
    assert_eq!(added_key.status, StatusCode::CREATED, "{added_key:?}");
    let accounts = test
        .by(&jane)
        .get(&format!(
            "/v1/orgs/{org}/publora/accounts?platform=linkedin"
        ))
        .body["accounts"]
        .clone();
    let account_ids: Vec<Value> = accounts
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["id"].clone())
        .collect();
    let chosen = test.by(&jane).post(
        &format!("/v1/orgs/{org}/advocates"),
        json!({ "accountIds": account_ids }),
    );
    assert_eq!(chosen.status, StatusCode::CREATED, "{chosen:?}");
    // Each advocate by its account's Publora id: { "linkedin-jane": "<advocate id>", … }.
    let mut advocate_by_platform_id = serde_json::Map::new();
    for advocate in chosen.body["advocates"].as_array().unwrap() {
        let account = accounts
            .as_array()
            .unwrap()
            .iter()
            .find(|account| account["id"] == advocate["accountId"])
            .unwrap();
        advocate_by_platform_id.insert(text(&account["platformId"]), advocate["id"].clone());
    }
    let tom_advocate = text(&advocate_by_platform_id["linkedin-tom"]);
    let opted_out = test.by(&jane).put(
        &format!("/v1/orgs/{org}/advocates/{tom_advocate}"),
        json!({ "reposts": false }),
    );
    assert_eq!(opted_out.status, StatusCode::OK, "{opted_out:?}");
    (jane, org, Value::Object(advocate_by_platform_id))
}

/// The boost's parts as `(advocate, channel, part, status)`, sorted.
fn parts_of(boost: &Value) -> Vec<(String, String, String, String)> {
    let mut parts: Vec<_> = boost["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| {
            (
                text(&part["advocateId"]),
                text(&part["channel"]),
                text(&part["part"]),
                text(&part["status"]),
            )
        })
        .collect();
    parts.sort();
    parts
}

/// Scheduled, a publication on Jane's and Tom's LinkedIn posts (and X) plans each advocate's
/// parts on the other's post, never on their own nor on X: Tom's like on Jane's, Jane's like and
/// repost on Tom's; each within its window after the post goes out. Rescheduled an hour later,
/// they move by the hour, kept. Back to a draft, they are cancelled; scheduled again with Jane
/// paused, only Tom's like is planned anew. Deleted, what waits is cancelled.
fn plans_moves_and_cancels_a_publications_boost(test: &Test) {
    let (jane, org, advocates) = acme_with_advocates(test, "sk_pub_agency_boosts");
    let (jane_advocate, tom_advocate) = (
        text(&advocates["linkedin-jane"]),
        text(&advocates["linkedin-tom"]),
    );
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.",
                "channels": ["linkedin-jane", "linkedin-tom", "twitter-jane"] }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let id = text(&drafted.body["id"]);
    let boost_path = format!("{publications}/{id}/boost");
    assert_eq!(
        test.by(&jane).get(&boost_path).body,
        json!({ "parts": [] }),
        "a draft plans nothing"
    );

    let at = now() + DAY;
    let scheduled = test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": at }),
    );
    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    let boost = test.by(&jane).get(&boost_path).body;
    let waiting = |advocate: &str, channel: &str, part: &str| {
        (
            advocate.to_string(),
            channel.to_string(),
            part.to_string(),
            "scheduled".to_string(),
        )
    };
    let mut planned = vec![
        waiting(&jane_advocate, "linkedin-tom", "reaction"),
        waiting(&jane_advocate, "linkedin-tom", "repost"),
        waiting(&tom_advocate, "linkedin-jane", "reaction"),
    ];
    planned.sort();
    assert_eq!(parts_of(&boost), planned, "{boost}");
    for part in boost["parts"].as_array().unwrap() {
        let due_at = part["dueAt"].as_i64().unwrap();
        let (earliest, latest) = match text(&part["part"]).as_str() {
            "reaction" => (at + 5 * MINUTE, at + HOUR),
            _ => (at + 2 * HOUR, at + 8 * HOUR),
        };
        assert!((earliest..=latest).contains(&due_at), "{part}");
        if part["part"] == "reaction" {
            assert_eq!(part["reaction"], "like", "{part}");
        }
    }

    // Rescheduled an hour later: the same parts, each an hour later.
    let rescheduled = test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": at + HOUR }),
    );
    assert_eq!(rescheduled.status, StatusCode::OK, "{rescheduled:?}");
    let moved = test.by(&jane).get(&boost_path).body;
    let due_by_id = |boost: &Value| -> Vec<(String, i64)> {
        let mut due: Vec<_> = boost["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| (text(&part["id"]), part["dueAt"].as_i64().unwrap()))
            .collect();
        due.sort();
        due
    };
    let shifted: Vec<(String, i64)> = due_by_id(&boost)
        .into_iter()
        .map(|(part_id, due_at)| (part_id, due_at + HOUR))
        .collect();
    assert_eq!(due_by_id(&moved), shifted);

    // Back to a draft: every part cancelled. Scheduled again with Jane paused: Tom's like alone.
    let unscheduled = test
        .by(&jane)
        .post(&format!("{publications}/{id}/unschedule"), json!({}));
    assert_eq!(unscheduled.status, StatusCode::OK, "{unscheduled:?}");
    let cancelled = test.by(&jane).get(&boost_path).body;
    assert!(
        parts_of(&cancelled)
            .iter()
            .all(|(_, _, _, status)| status == "cancelled"),
        "{cancelled}"
    );
    let paused = test.by(&jane).put(
        &format!("/v1/orgs/{org}/advocates/{jane_advocate}"),
        json!({ "paused": true }),
    );
    assert_eq!(paused.status, StatusCode::OK, "{paused:?}");
    test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": at }),
    );
    let replanned = parts_of(&test.by(&jane).get(&boost_path).body);
    let waiting_again: Vec<_> = replanned
        .iter()
        .filter(|(_, _, _, status)| status == "scheduled")
        .cloned()
        .collect();
    assert_eq!(
        waiting_again,
        [waiting(&tom_advocate, "linkedin-jane", "reaction")]
    );

    // Deleted: nothing waits.
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    let deleted = parts_of(&test.by(&jane).get(&boost_path).body);
    assert!(
        deleted
            .iter()
            .all(|(_, _, _, status)| status == "cancelled"),
        "{deleted:?}"
    );
}

fn main() {
    support::people::run(37, &tests![plans_moves_and_cancels_a_publications_boost]);
}
