//! Boosts (src/boosts.rs, src/publisher/boosting.rs), over HTTP on the real build
//! (packages/testing), against the stand-in Publora (packages/testing/src/publora.rs): a
//! publication scheduled plans its advocates' parts on each of its LinkedIn posts, the org's or a
//! member's own; they move as it is rescheduled, and are cancelled as it goes back to a draft or
//! is deleted; due, each goes out as its advocate's account on the post, or waits for a post not
//! out yet.
//!
//! A part falls due 5 minutes or more after its post, which no test waits for: a test makes it
//! due now in the API's D1 (`execute_sql`), then nudges the org with a write, which re-arms its
//! publisher.
//!
//! The stand-in reaches Jane on LinkedIn and X with every key, and Tom too with a key holding
//! "agency". Each test makes its own people and orgs (packages/testing/src/people.rs), and its
//! own key, so the tests run at once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use std::thread;
use std::time::{Duration, Instant};

use support::people::{Person, Test, text};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How long a test waits for the publisher to act on what fell due.
const SENT_WITHIN: Duration = Duration::from_secs(30);

/// Now, in milliseconds since the epoch.
fn now() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970");
    i64::try_from(since.as_millis()).expect("now fits in an i64")
}

/// Jane's org, its agency key reaching Jane's and Tom's LinkedIn accounts, both chosen as
/// advocates, neither commenting (comments are written and approved first: their own test),
/// Tom's opted out of reposts too; Jane, the org, and each advocate's id by Publora's id.
fn acme_with_advocates(test: &Test, key: &str) -> (Person, String, Value) {
    let (jane, org, advocates) = acme_with_commenting_advocates(test, key);
    for advocate in advocates.as_object().unwrap().values() {
        let no_comments = test.by(&jane).put(
            &format!("/v1/orgs/{org}/advocates/{}", text(advocate)),
            json!({ "comments": false }),
        );
        assert_eq!(no_comments.status, StatusCode::OK, "{no_comments:?}");
    }
    (jane, org, advocates)
}

/// Jane's org, its agency key reaching Jane's and Tom's LinkedIn accounts, both chosen as
/// advocates, each committing to comments, Tom opted out of reposts; Jane, the org, and each
/// advocate's id by Publora's id.
fn acme_with_commenting_advocates(test: &Test, key: &str) -> (Person, String, Value) {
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
        json!({ "boosted": true, "skips": [], "parts": [] }),
        "a draft is boosted by default, and plans nothing"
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

/// Makes every waiting part of `org`'s publication `publication`'s boost due now, then nudges the
/// org with a write (Jane's advocate's `about`), which re-arms its publisher.
fn make_boost_due_now(test: &Test, jane: &Person, org: &str, publication: &str) {
    test.api.execute_sql(&format!(
        "UPDATE schedules SET due_at = 0
         WHERE org_id = '{org}' AND publication_id = '{publication}' AND status = 'scheduled'"
    ));
    let advocates =
        test.by(jane).get(&format!("/v1/orgs/{org}/advocates")).body["advocates"].clone();
    let any_advocate = text(&advocates[0]["id"]);
    let nudged = test.by(jane).put(
        &format!("/v1/orgs/{org}/advocates/{any_advocate}"),
        json!({ "about": "Nudged." }),
    );
    assert_eq!(nudged.status, StatusCode::OK, "{nudged:?}");
}

/// Waits until `org`'s publication `publication`'s boost holds what `settled` accepts; the boost.
fn wait_for_boost(
    test: &Test,
    jane: &Person,
    boost_path: &str,
    settled: impl Fn(&Value) -> bool,
) -> Value {
    let started = Instant::now();
    loop {
        let boost = test.by(jane).get(boost_path).body;
        if settled(&boost) {
            return boost;
        }
        assert!(started.elapsed() < SENT_WITHIN, "still {boost}");
        thread::sleep(Duration::from_millis(250));
    }
}

/// Published now, a publication on Jane's LinkedIn post plans Tom's like (he opted out of
/// reposts; Jane never engages on her own post); due, it goes out as Tom's account, through the
/// org's key reaching it, on the post Publora made: a like on `urn:li:share:…`, the part done.
fn sends_an_advocates_part_on_the_post_as_their_account(test: &Test) {
    let key = "sk_pub_agency_boost_sends";
    let (jane, org, _) = acme_with_advocates(test, key);
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.", "channels": ["linkedin-jane"] }),
    );
    let id = text(&drafted.body["id"]);
    let published = test
        .by(&jane)
        .post(&format!("{publications}/{id}/publish"), json!({}));
    assert_eq!(published.status, StatusCode::OK, "{published:?}");
    let boost_path = format!("{publications}/{id}/boost");

    make_boost_due_now(test, &jane, &org, &id);
    let boost = wait_for_boost(test, &jane, &boost_path, |boost| {
        boost["parts"][0]["status"] == "done"
    });

    let tom_like = &boost["parts"][0];
    assert_eq!(tom_like["part"], "reaction", "{boost}");
    assert_eq!(tom_like["account"], "linkedin-tom");
    let reactions: Vec<_> = test
        .api
        .publora
        .sent_with(key)
        .into_iter()
        .filter(|sent| sent.path.contains("linkedin-reactions"))
        .collect();
    assert_eq!(reactions.len(), 1, "{reactions:?}");
    assert_eq!(reactions[0].body["platformId"], "linkedin-tom");
    assert_eq!(reactions[0].body["reactionType"], "LIKE");
    assert!(
        text(&reactions[0].body["postedId"]).starts_with("urn:li:share:"),
        "{reactions:?}"
    );
}

/// Scheduled for tomorrow, a publication's post is not out yet when its part is made due now:
/// the part waits, due again 5 minutes on, and nothing reaches Publora.
fn waits_for_a_post_not_out_yet(test: &Test) {
    let key = "sk_pub_agency_boost_waits";
    let (jane, org, _) = acme_with_advocates(test, key);
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.", "channels": ["linkedin-jane"] }),
    );
    let id = text(&drafted.body["id"]);
    let scheduled = test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": now() + DAY }),
    );
    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    let boost_path = format!("{publications}/{id}/boost");

    let looked_at = now();
    make_boost_due_now(test, &jane, &org, &id);
    let boost = wait_for_boost(test, &jane, &boost_path, |boost| {
        boost["parts"][0]["dueAt"].as_i64() > Some(0)
    });

    let tom_like = &boost["parts"][0];
    assert_eq!(tom_like["status"], "scheduled", "{boost}");
    assert!(
        tom_like["dueAt"].as_i64() >= Some(looked_at + 5 * MINUTE),
        "{boost}"
    );
    let reactions = test
        .api
        .publora
        .sent_with(key)
        .into_iter()
        .filter(|sent| sent.path.contains("linkedin-reactions"))
        .count();
    assert_eq!(reactions, 0);
}

/// Any member takes one advocate's waiting part off a post (not twice), and tries a failed one
/// again, due now, the failed one kept (not twice while the new one waits); a part of another
/// org's is not found.
fn cancels_and_retries_one_boost_part(test: &Test) {
    let (jane, org, advocates) = acme_with_advocates(test, "sk_pub_agency_boost_parts");
    let jane_advocate = text(&advocates["linkedin-jane"]);
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.", "channels": ["linkedin-tom"] }),
    );
    let id = text(&drafted.body["id"]);
    test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": now() + DAY }),
    );
    let boost = test
        .by(&jane)
        .get(&format!("{publications}/{id}/boost"))
        .body;
    // Jane's like and repost on Tom's post.
    let part_id = |boost: &Value, part: &str| {
        boost["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|boost_part| {
                boost_part["part"] == part && boost_part["advocateId"] == jane_advocate.as_str()
            })
            .map(|boost_part| text(&boost_part["id"]))
            .unwrap_or_else(|| panic!("no {part} in {boost}"))
    };
    let (like, repost) = (part_id(&boost, "reaction"), part_id(&boost, "repost"));
    let part_path =
        |part: &str, action: &str| format!("/v1/orgs/{org}/boost-parts/{part}/{action}");

    let cancelled = test
        .by(&jane)
        .post(&part_path(&repost, "cancel"), json!({}));
    assert_eq!(cancelled.status, StatusCode::OK, "{cancelled:?}");
    let statuses = parts_of(&cancelled.body);
    assert!(
        statuses.contains(&(
            jane_advocate.clone(),
            "linkedin-tom".to_string(),
            "repost".to_string(),
            "cancelled".to_string()
        )),
        "{statuses:?}"
    );
    assert_eq!(
        cancelled.body["skips"],
        json!([{ "advocateId": jane_advocate, "part": "repost" }]),
        "taken off, it is left out, rescheduled or not"
    );
    assert_eq!(
        test.by(&jane)
            .post(&part_path(&repost, "cancel"), json!({}))
            .status,
        StatusCode::CONFLICT
    );

    // The like failed (as the publisher would record it), then tried again: due now.
    test.api.execute_sql(&format!(
        "UPDATE schedules SET status = 'failed', error = 'Publora is down' WHERE id = '{like}'"
    ));
    let retried = test.by(&jane).post(&part_path(&like, "retry"), json!({}));
    assert_eq!(retried.status, StatusCode::OK, "{retried:?}");
    let likes: Vec<_> = parts_of(&retried.body)
        .into_iter()
        .filter(|(_, _, part, _)| part == "reaction")
        .map(|(_, _, _, status)| status)
        .collect();
    assert_eq!(likes.len(), 2, "the failed one kept: {likes:?}");
    assert!(likes.contains(&"failed".to_string()));
    assert_eq!(
        test.by(&jane)
            .post(&part_path(&like, "retry"), json!({}))
            .status,
        StatusCode::CONFLICT,
        "one waits on the post already"
    );
    assert_eq!(
        test.by(&jane)
            .post(&part_path("no-such-part", "cancel"), json!({}))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// The boost's parts still waiting, as `(advocate, channel, part)`, sorted.
fn waiting_parts_of(boost: &Value) -> Vec<(String, String, String)> {
    parts_of(boost)
        .into_iter()
        .filter(|(_, _, _, status)| status == "scheduled")
        .map(|(advocate, channel, part, _)| (advocate, channel, part))
        .collect()
}

/// Chosen on the draft, a boost leaving Jane's repost out plans without it; taken back once
/// scheduled, the repost is planned; Tom's like left out then is cancelled; turned off, every
/// part is, and scheduling again plans none. A skip naming no advocate of the org's is refused,
/// and a publication that isn't is not found.
fn chooses_a_publications_boost_before_and_after_scheduling(test: &Test) {
    let (jane, org, advocates) = acme_with_advocates(test, "sk_pub_agency_boost_choices");
    let (jane_advocate, tom_advocate) = (
        text(&advocates["linkedin-jane"]),
        text(&advocates["linkedin-tom"]),
    );
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.",
                "channels": ["linkedin-jane", "linkedin-tom"] }),
    );
    let id = text(&drafted.body["id"]);
    let boost_path = format!("{publications}/{id}/boost");
    let part = |advocate: &str, channel: &str, part: &str| {
        (advocate.to_string(), channel.to_string(), part.to_string())
    };

    // On the draft: Jane's repost left out.
    let no_jane_repost = json!({ "advocateId": jane_advocate, "part": "repost" });
    let chosen = test.by(&jane).put(
        &boost_path,
        json!({ "boosted": true, "skips": [no_jane_repost] }),
    );
    assert_eq!(chosen.status, StatusCode::OK, "{chosen:?}");
    assert_eq!(
        chosen.body,
        json!({ "boosted": true, "skips": [no_jane_repost], "parts": [] })
    );
    let scheduled = test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": now() + DAY }),
    );
    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    let mut likes_alone = vec![
        part(&jane_advocate, "linkedin-tom", "reaction"),
        part(&tom_advocate, "linkedin-jane", "reaction"),
    ];
    likes_alone.sort();
    assert_eq!(
        waiting_parts_of(&test.by(&jane).get(&boost_path).body),
        likes_alone
    );

    // Taken back once scheduled: Jane's repost planned, the likes kept.
    let taken_back = test
        .by(&jane)
        .put(&boost_path, json!({ "boosted": true, "skips": [] }));
    assert_eq!(taken_back.status, StatusCode::OK, "{taken_back:?}");
    let mut with_repost = likes_alone.clone();
    with_repost.push(part(&jane_advocate, "linkedin-tom", "repost"));
    with_repost.sort();
    assert_eq!(waiting_parts_of(&taken_back.body), with_repost);

    // Tom's like left out: cancelled.
    let no_tom_like = test.by(&jane).put(
        &boost_path,
        json!({ "boosted": true,
                "skips": [{ "advocateId": tom_advocate, "part": "reaction" }] }),
    );
    let mut jane_alone = vec![
        part(&jane_advocate, "linkedin-tom", "reaction"),
        part(&jane_advocate, "linkedin-tom", "repost"),
    ];
    jane_alone.sort();
    assert_eq!(waiting_parts_of(&no_tom_like.body), jane_alone);

    // Turned off: nothing waits, nor after scheduling again.
    let off = test
        .by(&jane)
        .put(&boost_path, json!({ "boosted": false, "skips": [] }));
    assert_eq!(off.body["boosted"], false, "{off:?}");
    assert_eq!(waiting_parts_of(&off.body), []);
    test.by(&jane)
        .post(&format!("{publications}/{id}/unschedule"), json!({}));
    test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": now() + DAY }),
    );
    assert_eq!(waiting_parts_of(&test.by(&jane).get(&boost_path).body), []);

    // A skip of no advocate of the org's; a publication that isn't.
    let stranger = test.by(&jane).put(
        &boost_path,
        json!({ "boosted": true,
                "skips": [{ "advocateId": "no-such-advocate", "part": "repost" }] }),
    );
    assert_eq!(stranger.status, StatusCode::BAD_REQUEST, "{stranger:?}");
    let missing = test.by(&jane).put(
        &format!("{publications}/no-such-publication/boost"),
        json!({ "boosted": true, "skips": [] }),
    );
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{missing:?}");
}

/// On the draft, a post on Jane's and Tom's LinkedIn needs Tom's comment on Jane's post and
/// Jane's on Tom's; scheduling is refused while either is missing or waits to be approved. The
/// writer's comments wait; a member's edit approves one, the rest approved at once; an approved
/// one is never written over. Scheduled, each approved comment is a part, its text as approved;
/// a comment's text over LinkedIn's limit, or for an advocate the boost has none for, is refused.
fn writes_and_approves_comments_before_sending(test: &Test) {
    let (jane, org, advocates) =
        acme_with_commenting_advocates(test, "sk_pub_agency_boost_comments");
    let (jane_advocate, tom_advocate) = (
        text(&advocates["linkedin-jane"]),
        text(&advocates["linkedin-tom"]),
    );
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "We shipped the routing change.",
                "channels": ["linkedin-jane", "linkedin-tom"] }),
    );
    let id = text(&drafted.body["id"]);
    let comments_path = format!("{publications}/{id}/boost/comments");
    let schedule = || {
        test.by(&jane).post(
            &format!("{publications}/{id}/schedule"),
            json!({ "at": now() + DAY }),
        )
    };

    // Two comments needed, none written: sending refused.
    let needed = test.by(&jane).get(&comments_path).body;
    assert_eq!(needed["postText"], "We shipped the routing change.");
    let mut slots: Vec<(String, String)> = needed["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|slot| (text(&slot["advocateId"]), text(&slot["channel"])))
        .collect();
    slots.sort();
    let mut expected_slots = vec![
        (jane_advocate.clone(), "linkedin-tom".to_string()),
        (tom_advocate.clone(), "linkedin-jane".to_string()),
    ];
    expected_slots.sort();
    assert_eq!(slots, expected_slots);
    assert_eq!(schedule().status, StatusCode::CONFLICT);

    // The writer's comments, waiting; one for an advocate on their own post refused.
    let own_post = test.by(&jane).put(
        &comments_path,
        json!({ "comments": [{ "advocateId": jane_advocate, "channel": "linkedin-jane",
                               "text": "Proud of my own post." }] }),
    );
    assert_eq!(own_post.status, StatusCode::BAD_REQUEST, "{own_post:?}");
    let too_long = test.by(&jane).put(
        &comments_path,
        json!({ "comments": [{ "advocateId": jane_advocate, "channel": "linkedin-tom",
                               "text": "é".repeat(1_251) }] }),
    );
    assert_eq!(too_long.status, StatusCode::BAD_REQUEST, "{too_long:?}");
    let written = test.by(&jane).put(
        &comments_path,
        json!({ "comments": [
            { "advocateId": jane_advocate, "channel": "linkedin-tom",
              "text": "  The routing change cut our delivery times.  " },
            { "advocateId": tom_advocate, "channel": "linkedin-jane",
              "text": "Proud of what the team shipped." }
        ] }),
    );
    assert_eq!(written.status, StatusCode::OK, "{written:?}");
    let comment_of = |slots: &Value, advocate: &str| -> Value {
        slots["slots"]
            .as_array()
            .unwrap()
            .iter()
            .find(|slot| slot["advocateId"] == advocate)
            .map(|slot| slot["comment"].clone())
            .unwrap()
    };
    let jane_comment = comment_of(&written.body, &jane_advocate);
    assert_eq!(
        jane_comment["text"],
        "The routing change cut our delivery times."
    );
    assert_eq!(jane_comment["approvedAt"], Value::Null);
    assert_eq!(
        schedule().status,
        StatusCode::CONFLICT,
        "written, not approved"
    );

    // Jane edits hers (approved as it is); Tom's approved with the rest; the writer again
    // leaves the approved alone.
    let edited = test.by(&jane).put(
        &format!(
            "/v1/orgs/{org}/boost-comments/{}",
            text(&jane_comment["id"])
        ),
        json!({ "text": "Our delivery times fell by a third.", "approved": true }),
    );
    assert_eq!(edited.status, StatusCode::OK, "{edited:?}");
    let tom_comment = comment_of(&edited.body, &tom_advocate);
    let approved = test.by(&jane).post(
        &format!("/v1/orgs/{org}/boost-comments/approve"),
        json!({ "ids": [tom_comment["id"], "no-such-comment"] }),
    );
    assert_eq!(approved.body, json!({ "approved": 1 }));
    let rewritten = test.by(&jane).put(
        &comments_path,
        json!({ "comments": [{ "advocateId": tom_advocate, "channel": "linkedin-jane",
                               "text": "Written over?" }] }),
    );
    assert_eq!(
        comment_of(&rewritten.body, &tom_advocate)["text"],
        "Proud of what the team shipped.",
        "an approved comment is never written over"
    );

    // Scheduled: each approved comment a part, as approved.
    assert_eq!(schedule().status, StatusCode::OK);
    let boost = test
        .by(&jane)
        .get(&format!("{publications}/{id}/boost"))
        .body;
    let mut comment_texts: Vec<String> = boost["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|part| part["part"] == "comment")
        .map(|part| text(&part["text"]))
        .collect();
    comment_texts.sort();
    assert_eq!(
        comment_texts,
        [
            "Our delivery times fell by a third.",
            "Proud of what the team shipped."
        ]
    );
}

fn main() {
    support::people::run(
        37,
        &tests![
            writes_and_approves_comments_before_sending,
            plans_moves_and_cancels_a_publications_boost,
            sends_an_advocates_part_on_the_post_as_their_account,
            waits_for_a_post_not_out_yet,
            cancels_and_retries_one_boost_part,
            chooses_a_publications_boost_before_and_after_scheduling,
        ],
    );
}
