//! Insights (src/insights.rs), over HTTP on the real build (packages/testing), against a stand-in
//! of Publora (packages/testing/src/publora.rs): what went out in a period, each post read and
//! measured, by week, best time, what works and the best publications; a period refused without
//! both ends, backwards or too long; and the same from the pretend Publora.
//!
//! Each test makes its own people and orgs, and gives its org a Publora key of its own, so the
//! tests run at once without meeting, and each reads back only what was sent with its key.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

/// 2026-10-15T00:00:00Z and 2026-10-25T00:00:00Z, in milliseconds: the period read.
const AFTER: i64 = 1_792_022_400_000;
const BEFORE: i64 = 1_792_886_400_000;

/// Saves `key` as `org`'s Publora key, as its admin `by`.
fn save_key(by: &As<'_>, org: &str, key: &str) {
    let saved = by.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
}

/// Drafts `content` on `channels` with `extra` parts, as `by`; its id.
fn drafted(by: &As<'_>, org: &str, content: &str, channels: &[&str], extra: Value) -> String {
    let mut body = json!({ "content": content, "channels": channels });
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    let drafted = by.post(&format!("/v1/orgs/{org}/publications"), body);
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    text(&drafted.body["id"])
}

/// The insights of the period, as `by`.
fn insights(by: &As<'_>, org: &str, query: &str) -> support::Answer {
    by.get(&format!("/v1/orgs/{org}/insights?{query}"))
}

/// Two publications out within the period (one tagged, on LinkedIn and Bluesky; one on LinkedIn)
/// and one before it: the period's two read and measured, by week, best time (none yet, too
/// few), what works and the best of them.
fn reads_what_went_out_in_a_period(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    test.by(&lina).org("Elsewhere");
    let key = "key-insights";
    save_key(&test.by(&jane), &org, key);
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/content-tags"),
        json!({ "name": "Hiring" }),
    );
    let tag = text(&tag.body["id"]);

    let both = drafted(
        &test.by(&jane),
        &org,
        "Hiring is a team sport.",
        &["linkedin-jane", "bluesky-jane"],
        json!({ "tagIds": [tag] }),
    );
    let linkedin = drafted(
        &test.by(&jane),
        &org,
        "Ship small.",
        &["linkedin-jane"],
        json!({}),
    );
    let before = drafted(
        &test.by(&jane),
        &org,
        "Old news.",
        &["linkedin-jane"],
        json!({}),
    );
    let publora = &test.api.publora;
    publora.publish_at(key, &both, "2026-10-19T09:00:00.000Z");
    publora.publish_at(key, &linkedin, "2026-10-21T13:00:00.000Z");
    publora.publish_at(key, &before, "2026-09-01T09:00:00.000Z");

    let read = insights(
        &test.by(&jane),
        &org,
        &format!("after={AFTER}&before={BEFORE}"),
    );
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    let body = &read.body;
    assert_eq!(
        (body["publications"].clone(), body["posts"].clone()),
        (json!(2), json!(3))
    );

    // One week: LinkedIn's two posts, 1,200 impressions and 40 interactions each (36 reactions,
    // 4 reposts), and Bluesky's 53 (42 + 3 + 7 + 1), outside the rate.
    let week = &body["weeks"][0];
    assert_eq!(week["start"], "2026-10-19");
    assert_eq!(
        (
            week["posts"].clone(),
            week["impressions"].clone(),
            week["interactions"].clone()
        ),
        (json!(3), json!(2_400), json!(133))
    );
    assert!((week["rate"].as_f64().unwrap() - 80.0 / 2_400.0).abs() < 1e-9);

    // Too few posts for a best time; the tagged one in what works; the two-channel one first.
    let channels: Vec<&str> = body["bestTimes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|time| time["channel"].as_str().unwrap())
        .collect();
    assert_eq!(channels, ["bluesky-jane", "linkedin-jane"]);
    assert!(body["bestTimes"][1]["best"].is_null());
    assert_eq!(body["whatWorks"]["tags"][0]["key"], "Hiring");
    assert_eq!(body["whatWorks"]["formats"][0]["key"], "text");
    assert_eq!(body["top"]["byInteractions"][0]["id"], json!(both));
    assert_eq!(body["top"]["byInteractions"][0]["interactions"], 93);
    assert_eq!(
        body["top"]["byInteractions"][0]["title"],
        "Hiring is a team sport."
    );

    // A period without both ends, backwards, or over 92 days; none outside the org.
    let day = 24 * 60 * 60 * 1000;
    for refused in [
        format!("after={AFTER}"),
        format!("after={BEFORE}&before={AFTER}"),
        format!("after={AFTER}&before={}", AFTER + 93 * day),
    ] {
        let answer = insights(&test.by(&jane), &org, &refused);
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    let outside = insights(
        &test.by(&lina),
        &org,
        &format!("after={AFTER}&before={BEFORE}"),
    );
    assert_eq!(outside.status, StatusCode::NOT_FOUND, "{outside:?}");
}

/// With the pretend Publora on, a post published now is in the last day's insights, with its
/// made-up figures; X's, which Publora doesn't measure, is not.
fn reads_the_pretend_publoras_insights(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let on = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(on.status, StatusCode::OK, "{on:?}");
    let id = drafted(
        &test.by(&jane),
        &org,
        "Hiring is a team sport.",
        &["linkedin-mock-jane", "twitter-mock-jane"],
        json!({}),
    );
    let out = test.by(&jane).post(
        &format!("/v1/orgs/{org}/publications/{id}/publish"),
        json!({}),
    );
    assert_eq!(out.status, StatusCode::OK, "{out:?}");

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let day = 24 * 60 * 60 * 1000;
    let read = insights(
        &test.by(&jane),
        &org,
        &format!("after={}&before={}", now - day, now + 60_000),
    );
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    assert_eq!(
        (
            read.body["publications"].clone(),
            read.body["posts"].clone()
        ),
        (json!(1), json!(1))
    );
    assert!(
        read.body["weeks"][0]["impressions"]
            .as_u64()
            .is_some_and(|count| count >= 300)
    );
}

fn main() {
    support::people::run(
        23,
        &tests![
            reads_what_went_out_in_a_period,
            reads_the_pretend_publoras_insights,
        ],
    );
}
