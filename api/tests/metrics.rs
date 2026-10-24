//! Metrics (src/metrics.rs), over HTTP on the real build (packages/testing), against a stand-in
//! of Publora (packages/testing/src/publora.rs): how a publication did on each channel, each
//! post linked, read from Publora as asked (LinkedIn's one post a call, Mastodon's and Bluesky's
//! together), none where Publora reports none or the org's plan has no analytics; a channel's
//! followers and totals; what went out listed the latest out first; and the same made up by the
//! pretend Publora.
//!
//! Each test makes its own people and orgs, and gives its org a Publora key of its own, so the
//! tests run at once without meeting, and each reads back only what was sent with its key.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

/// Saves `key` as `org`'s Publora key, as its admin `by`.
fn save_key(by: &As<'_>, org: &str, key: &str) {
    let saved = by.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
}

/// Drafts a publication on `channels` and publishes it now, as `by`; its id.
fn published(by: &As<'_>, org: &str, channels: &[&str]) -> String {
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = by.post(
        &publications,
        json!({ "content": "Hiring is a team sport.", "channels": channels }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let id = text(&drafted.body["id"]);
    let out = by.post(&format!("{publications}/{id}/publish"), json!({}));
    assert_eq!(out.status, StatusCode::OK, "{out:?}");
    id
}

/// The post on `channel` in a metrics answer.
fn on<'a>(answer: &'a Value, channel: &str) -> &'a Value {
    answer["posts"]
        .as_array()
        .and_then(|posts| posts.iter().find(|post| post["channel"] == channel))
        .unwrap_or_else(|| panic!("no post on {channel}: {answer}"))
}

/// A published publication's metrics: LinkedIn's five figures (one it couldn't give, none),
/// Bluesky's counters, none on X, which Publora doesn't measure; each linked. Before it is out,
/// none, and no link. LinkedIn is asked once per post, Mastodon and Bluesky together.
fn reads_how_each_post_did(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    test.by(&lina).org("Elsewhere");
    let key = "key-metrics";
    save_key(&test.by(&jane), &org, key);
    let channels = ["linkedin-jane", "twitter-jane", "bluesky-jane"];

    // Not out yet: nothing to count, nothing to link to.
    let drafted = test.by(&jane).post(
        &format!("/v1/orgs/{org}/publications"),
        json!({ "content": "Draft only.", "channels": ["linkedin-jane"] }),
    );
    let draft = text(&drafted.body["id"]);
    let waiting = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/publications/{draft}/metrics"));
    assert_eq!(waiting.status, StatusCode::OK, "{waiting:?}");
    assert_eq!(on(&waiting.body, "linkedin-jane")["unmeasured"], "not-out");
    assert_eq!(on(&waiting.body, "linkedin-jane")["link"], Value::Null);

    // Out: how each did, and where it is.
    let id = published(&test.by(&jane), &org, &channels);
    let read = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/publications/{id}/metrics"));
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    assert_eq!(read.body["id"], json!(id));

    let linkedin = on(&read.body, "linkedin-jane");
    assert_eq!(linkedin["platform"], "linkedin");
    assert!(
        linkedin["link"].as_str().is_some_and(
            |link| link.starts_with("https://www.linkedin.com/feed/update/urn:li:share:")
        ),
        "{linkedin}"
    );
    assert_eq!(
        linkedin["metrics"],
        json!({ "impressions": 1200, "reach": 800, "reactions": 36, "comments": null,
                "reposts": 4, "quotes": null, "saves": null })
    );
    assert_eq!(linkedin["unmeasured"], Value::Null);

    let x = on(&read.body, "twitter-jane");
    assert_eq!(x["metrics"], Value::Null);
    assert_eq!(x["unmeasured"], "unreported");
    assert!(
        x["link"]
            .as_str()
            .is_some_and(|link| link.starts_with("https://x.com/i/web/status/")),
        "{x}"
    );

    let bluesky = on(&read.body, "bluesky-jane");
    assert_eq!(bluesky["metrics"]["reactions"], 42);
    assert_eq!(bluesky["metrics"]["impressions"], Value::Null);
    assert_eq!(
        bluesky["link"],
        json!(format!("https://bsky.app/profile/did:plc:jane/post/{id}"))
    );

    let asked: Vec<String> = test
        .api
        .publora
        .sent_with(key)
        .iter()
        .filter(|sent| sent.path.contains("statistics"))
        .map(|sent| sent.path.clone())
        .collect();
    assert_eq!(asked, ["post-statistics", "linkedin-post-statistics"]);

    // What went out is listed the latest out first.
    let listed = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/publications?status=published"));
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert!(
        test.api
            .publora
            .sent_with(key)
            .iter()
            .any(|sent| sent.path.contains("status=published")
                && sent.path.contains("sortBy=scheduledTime&sortOrder=desc")),
        "listed by when it went out, the latest first"
    );

    // None of that id, and none outside the org.
    let missing = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/publications/g0/metrics"));
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{missing:?}");
    let outside = test
        .by(&lina)
        .get(&format!("/v1/orgs/{org}/publications/{id}/metrics"));
    assert_eq!(outside.status, StatusCode::NOT_FOUND, "{outside:?}");
}

/// A channel's totals: a LinkedIn one's followers and how its posts did together, a Bluesky
/// one's followers alone, none on X; a 404 for a channel Publora hasn't, or on a platform we
/// don't publish to.
fn reads_a_channels_totals(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    save_key(&test.by(&jane), &org, "key-totals");
    let stats = |channel: &str| {
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/channels/{channel}/stats"))
    };

    let linkedin = stats("linkedin-jane");
    assert_eq!(linkedin.status, StatusCode::OK, "{linkedin:?}");
    assert_eq!(linkedin.body["followers"], 1234);
    assert_eq!(linkedin.body["totals"]["impressions"], 45230);
    assert_eq!(linkedin.body["totals"]["comments"], 256);
    assert_eq!(linkedin.body["unmeasured"], Value::Null);

    let bluesky = stats("bluesky-jane");
    assert_eq!(bluesky.body["followers"], 321);
    assert_eq!(bluesky.body["totals"], Value::Null);

    let x = stats("twitter-jane");
    assert_eq!(x.status, StatusCode::OK, "{x:?}");
    assert_eq!(x.body["unmeasured"], "unreported");
    assert_eq!(x.body["followers"], Value::Null);

    assert_eq!(stats("linkedin-gone").status, StatusCode::NOT_FOUND);
    assert_eq!(stats("myspace-jane").status, StatusCode::NOT_FOUND);
}

/// On a plan without analytics (a Starter key), each post is still linked, with no metrics and
/// `plan` saying why; a channel's totals too.
fn says_when_the_plan_has_no_analytics(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    save_key(&test.by(&jane), &org, "starter-metrics");
    let id = published(&test.by(&jane), &org, &["linkedin-jane", "bluesky-jane"]);

    let read = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/publications/{id}/metrics"));
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    for channel in ["linkedin-jane", "bluesky-jane"] {
        let post = on(&read.body, channel);
        assert_eq!(post["unmeasured"], "plan", "{post}");
        assert_eq!(post["metrics"], Value::Null);
        assert!(post["link"].is_string(), "{post}");
    }

    let totals = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/channels/linkedin-jane/stats"));
    assert_eq!(totals.status, StatusCode::OK, "{totals:?}");
    assert_eq!(totals.body["unmeasured"], "plan");
    assert_eq!(totals.body["totals"], Value::Null);
}

/// With the pretend Publora on, a published post's metrics are made up, the same each time, with
/// no link (its id is the pretend one's); none on X; a pretend channel has followers.
fn makes_up_the_pretend_publoras_metrics(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let on_mock = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(on_mock.status, StatusCode::OK, "{on_mock:?}");
    let id = published(
        &test.by(&jane),
        &org,
        &["linkedin-mock-jane", "twitter-mock-jane"],
    );
    let metrics = format!("/v1/orgs/{org}/publications/{id}/metrics");

    let read = test.by(&jane).get(&metrics);
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    let linkedin = on(&read.body, "linkedin-mock-jane");
    assert!(
        linkedin["metrics"]["impressions"]
            .as_u64()
            .is_some_and(|count| (300..3_000).contains(&count)),
        "{linkedin}"
    );
    assert_eq!(linkedin["link"], Value::Null);
    assert_eq!(
        on(&read.body, "twitter-mock-jane")["unmeasured"],
        "unreported"
    );
    assert_eq!(
        test.by(&jane).get(&metrics).body,
        read.body,
        "the same each time"
    );

    let totals = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/channels/linkedin-mock-jane/stats"));
    assert_eq!(totals.status, StatusCode::OK, "{totals:?}");
    assert!(
        totals.body["followers"]
            .as_u64()
            .is_some_and(|count| count >= 100)
    );
    let unknown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/channels/linkedin-jane/stats"));
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{unknown:?}");
}

fn main() {
    support::people::run(
        22,
        &tests![
            reads_how_each_post_did,
            reads_a_channels_totals,
            says_when_the_plan_has_no_analytics,
            makes_up_the_pretend_publoras_metrics,
        ],
    );
}
