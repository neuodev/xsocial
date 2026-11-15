//! The publisher (src/publisher.rs), run by the org's Durable Object, over HTTP on the real build
//! (packages/testing), sending to a stand-in of Publora (packages/testing/src/publora.rs), never to
//! Publora: "Post now", the org's object sending a part as it falls due, what Publora refuses,
//! and what waits until publishing is set up.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), and gives its org a
//! Publora key of its own, so the tests run at once without meeting, and each reads back only
//! what was sent with its key.

use xsocial_testing::{self as support, tests};

use std::thread;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::Answer;
use support::people::{As, Person, Test, text};
use support::publora::LIMITED_FOR;

/// How long a test waits for the org's object to send what fell due.
const SENT_WITHIN: Duration = Duration::from_secs(15);

/// Jane's lead's post, as Apify collects it: LinkedIn's activity 7001, shared as 8001.
fn post() -> Value {
    json!({ "kind": "post", "externalId": "7001",
            "url": "https://www.linkedin.com/feed/update/urn:li:activity:7001",
            "text": "We're hiring!", "occurredAt": 1_791_000_000_000_i64,
            "raw": { "id": "7001", "shareUrn": "urn:li:share:8001" } })
}

/// Jane's lead's comment 7004, on the post 7003, as Apify collects it: where it is is in its link.
fn comment() -> Value {
    json!({ "kind": "comment", "externalId": "7004",
            "url": "https://www.linkedin.com/feed/update/urn:li:activity:7003?commentUrn=urn%3Ali%3Acomment%3A%28activity%3A7003%2C7004%29",
            "text": "Congrats!", "occurredAt": 1_791_000_060_000_i64,
            "target": { "url": "https://www.linkedin.com/feed/update/urn:li:activity:7003" },
            "raw": { "id": "7004" } })
}

/// Jane, in her org with her lead's post and comment collected and written for; the org's
/// Publora key `key` saved, her LinkedIn connection chosen. Her, the org, and the post's and the
/// comment's activities.
fn set_up(test: &Test, key: &str) -> (Person, String, String, String) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    test.by(&jane)
        .scraped_items(&org, &lead, vec![post(), comment()]);
    test.by(&jane).write_all(&org, |_| None);
    test.by(&jane).publishing(&org, key);
    let post = test.by(&jane).activity(&org, "7001");
    let comment = test.by(&jane).activity(&org, "7004");
    (jane, org, post, comment)
}

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Publishing {
    fn publishing(&self, org: &str, key: &str);
    fn activity(&self, org: &str, id: &str) -> String;
    fn schedule(&self, org: &str, activity: &str, query: &str, engage: Value) -> Answer;
    fn parts(&self, org: &str, activity: &str) -> Vec<(String, String)>;
}

impl Publishing for As<'_> {
    /// Sets the org up to publish: its Publora key `key`, then the user's identity (Jane's
    /// LinkedIn account, which the key reaches), in Cairo's time zone, with a daily limit their
    /// leads are far from (so the publisher checks it each run). What falls due goes at once,
    /// at any hour.
    fn publishing(&self, org: &str, key: &str) {
        let saved = self.put(
            &format!("/v1/orgs/{org}/secrets/publora-key"),
            json!({ "value": key }),
        );
        assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
        let chosen = self.put(
            &format!("/v1/orgs/{org}/me/settings"),
            json!({ "publoraPlatform": "linkedin-jane", "timeZone": "Africa/Cairo",
                    "dailyLimit": 10 }),
        );
        assert_eq!(chosen.status, StatusCode::OK, "{chosen:?}");
    }

    /// The id of `org`'s activity of LinkedIn id `id`, from the feed.
    fn activity(&self, org: &str, id: &str) -> String {
        let feed = self.get(&format!("/v1/orgs/{org}/feed"));
        let found = feed.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .find(|activity| text(&activity["url"]).contains(id))
            .unwrap_or_else(|| panic!("{id} in the feed"));
        text(&found["id"])
    }

    fn schedule(&self, org: &str, activity: &str, query: &str, engage: Value) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/activities/{activity}/schedules{query}"),
            engage,
        )
    }

    /// The user's schedules of `activity`'s proposal, as `(part, status)`, the earliest first.
    fn parts(&self, org: &str, activity: &str) -> Vec<(String, String)> {
        let answer = self.get(&format!("/v1/orgs/{org}/activities/{activity}/schedules"));
        answer.body["schedules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|schedule| (text(&schedule["part"]), text(&schedule["status"])))
            .collect()
    }
}

fn parts(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(part, status)| (part.to_string(), status.to_string()))
        .collect()
}

/// "Post now" sends each part at once, in order, as the member's own LinkedIn connection, where
/// the activity is on LinkedIn: the post through its share, a reply in its comment's thread.
/// Each is recorded as the member's engagement, made by the schedule.
fn posts_now_as_the_members_connection(test: &Test) {
    let key = "key-posts-now";
    let (jane, org, post, comment) = set_up(test, key);

    let posted = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": true, "comment": "Well said!" }),
    );
    assert_eq!(posted.status, StatusCode::OK, "{posted:?}");
    let replied = test.by(&jane).schedule(
        &org,
        &comment,
        "?now=true",
        json!({ "reaction": null, "repost": false, "comment": "Thanks!" }),
    );
    assert_eq!(replied.status, StatusCode::OK, "{replied:?}");

    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[
            ("reaction", "done"),
            ("repost", "done"),
            ("comment", "done")
        ])
    );
    let sent: Vec<(String, Value)> = test
        .api
        .publora
        .sent_with(key)
        .into_iter()
        .map(|sent| (format!("{} {}", sent.method, sent.path), sent.body))
        .collect();
    assert_eq!(
        sent,
        [
            (
                "POST linkedin-reactions".to_string(),
                json!({ "postedId": "urn:li:share:8001", "platformId": "linkedin-jane",
                        "reactionType": "LIKE" })
            ),
            (
                "POST linkedin-reshare".to_string(),
                json!({ "platformId": "linkedin-jane", "parent": "urn:li:share:8001" })
            ),
            (
                "POST linkedin-comments".to_string(),
                json!({ "postedId": "urn:li:share:8001", "message": "Well said!",
                        "platformId": "linkedin-jane" })
            ),
            (
                "POST linkedin-comments".to_string(),
                json!({ "postedId": "urn:li:activity:7003", "message": "Thanks!",
                        "platformId": "linkedin-jane",
                        "parentComment": "urn:li:comment:(urn:li:activity:7003,7004)" })
            ),
        ]
    );
    let engagements = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/engagements"));
    // Made a moment apart, which may be the same millisecond here: sorted by part.
    let mut made: Vec<(String, String, Value)> = engagements.body["engagements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|engagement| {
            (
                text(&engagement["part"]),
                text(&engagement["source"]),
                engagement["linkedinUrn"].clone(),
            )
        })
        .collect();
    made.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        made,
        [
            (
                "comment".to_string(),
                "schedule".to_string(),
                json!("urn:li:comment:(urn:li:share:8001,9002)")
            ),
            ("reaction".to_string(), "schedule".to_string(), Value::Null),
            (
                "repost".to_string(),
                "schedule".to_string(),
                json!("urn:li:share:9001")
            ),
        ]
    );
}

/// What Publora refuses (here a 400, no failure in passing) fails its schedule with why, in
/// words to act on; retried once the cause is fixed, it is due at once, and the org's object
/// sends it on its own.
fn sends_a_retried_part_as_it_falls_due(test: &Test) {
    let refused_key = "refuse-400";
    let (jane, org, post, _) = set_up(test, refused_key);

    let refused = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "celebrate", "repost": false, "comment": null }),
    );
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{refused:?}");
    assert!(
        refused
            .error()
            .starts_with("Could not publish it: Publora answered 400"),
        "{refused:?}"
    );
    let schedules = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/schedules"));
    let failed = &schedules.body["schedules"][0];
    assert_eq!(failed["status"], "failed");
    let failed = text(&failed["id"]);

    let key = "key-retried";
    test.by(&jane).publishing(&org, key);
    let retried = test.by(&jane).post(
        &format!("/v1/orgs/{org}/schedules/{failed}/retry"),
        json!({}),
    );
    assert_eq!(retried.status, StatusCode::OK, "{retried:?}");

    let started = Instant::now();
    while test.by(&jane).parts(&org, &post)
        != parts(&[("reaction", "failed"), ("reaction", "done")])
    {
        assert!(
            started.elapsed() < SENT_WITHIN,
            "sent on its own: {:?}",
            test.by(&jane).parts(&org, &post)
        );
        thread::sleep(Duration::from_millis(250));
    }
    let sent = test.api.publora.sent_with(key);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body["reactionType"], "PRAISE");
}

/// What fails in passing (Publora's 500) goes back in the queue, to be tried again 5 minutes
/// later, rather than failing: Post now says when.
fn retries_a_part_that_failed_in_passing(test: &Test) {
    let (jane, org, post, _) = set_up(test, "refuse-500");
    let passing_failure = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(
        passing_failure.status,
        StatusCode::BAD_GATEWAY,
        "{passing_failure:?}"
    );
    assert!(
        passing_failure
            .error()
            .starts_with("Could not publish it yet: Publora answered 500"),
        "{passing_failure:?}"
    );
    assert!(
        passing_failure.error().contains("It is tried again at"),
        "{passing_failure:?}"
    );
    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[("reaction", "scheduled")]),
        "back in the queue, not failed"
    );
    let jane_schedules = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/schedules"));
    let retry_due_at = jane_schedules.body["schedules"][0]["dueAt"]
        .as_i64()
        .unwrap_or_default();
    assert!(
        retry_due_at >= now() + 4 * MINUTE,
        "due about 5 minutes later: {jane_schedules:?}"
    );
}

/// A part that failed on a lead given to another member since is cancelled with the lead's
/// change of hands, and retrying it is refused: it never goes out as the previous owner.
fn cancels_a_failed_part_of_a_lead_given_to_another(test: &Test) {
    let (jane, org, post, _) = set_up(test, "refuse-400");
    let refused_like = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(
        refused_like.status,
        StatusCode::BAD_GATEWAY,
        "{refused_like:?}"
    );
    let jane_schedules = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/schedules"));
    let failed_id = text(&jane_schedules.body["schedules"][0]["id"]);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);

    let reassigned = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/owner"),
        json!({ "leads": ["https://www.linkedin.com/in/jane-doe"], "owner": omar.id }),
    );
    assert_eq!(reassigned.body["assigned"], 1, "{reassigned:?}");
    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[("reaction", "cancelled")])
    );
    let retried = test.by(&jane).post(
        &format!("/v1/orgs/{org}/schedules/{failed_id}/retry"),
        json!({}),
    );
    assert_eq!(retried.status, StatusCode::CONFLICT, "{retried:?}");
}

/// When LinkedIn limits the account (429, asking to wait two hours), nothing fails: the part
/// goes back in the queue, and the member's whole queue, a reply scheduled before it too, is
/// re-timed from the end of the pause, in order, its gaps doubled (20 minutes at least). While
/// paused, nothing more reaches Publora: "Post now" is answered with when it goes instead.
fn queues_what_linkedin_limits_after_the_pause(test: &Test) {
    let key = "refuse-429";
    let (jane, org, post, comment) = set_up(test, key);
    let before = now();
    let pace = || {
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/me/settings"))
            .body["pace"]
            .clone()
    };
    assert_eq!(
        pace(),
        json!({ "pausedUntil": null, "minGapMinutes": 10, "maxGapMinutes": 20,
                "mostADay": null, "strikes": 0 })
    );
    let replied = test.by(&jane).schedule(
        &org,
        &comment,
        "",
        json!({ "reaction": null, "repost": false, "comment": "Thanks!" }),
    );
    assert_eq!(replied.status, StatusCode::OK, "{replied:?}");

    let limited = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "celebrate", "repost": false, "comment": null }),
    );
    let again = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": null, "repost": true, "comment": null }),
    );

    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS, "{limited:?}");
    assert!(
        limited
            .error()
            .starts_with("LinkedIn is limiting your account for now: it is queued, to go out from"),
        "{limited:?}"
    );
    assert_eq!(again.status, StatusCode::TOO_MANY_REQUESTS, "{again:?}");
    // The queue, soonest first, all of it waiting until after the pause: the like, the reply,
    // and the repost asked for at once (due then, so first once the pause is over).
    let queue = test.by(&jane).get(&format!("/v1/orgs/{org}/schedules"));
    let due: Vec<(String, String, i64)> = queue.body["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|schedule| {
            (
                text(&schedule["part"]),
                text(&schedule["status"]),
                schedule["dueAt"].as_i64().unwrap(),
            )
        })
        .collect();
    let mut parts: Vec<(&str, &str)> = due
        .iter()
        .map(|(part, status, _)| (part.as_str(), status.as_str()))
        .collect();
    parts.sort_unstable();
    assert_eq!(
        parts,
        [
            ("comment", "scheduled"),
            ("reaction", "scheduled"),
            ("repost", "scheduled")
        ]
    );
    let times: Vec<i64> = due.iter().map(|(_, _, at)| *at).collect();
    assert!(times[0] >= before + LIMITED_FOR * 1000, "{times:?}");
    assert!(
        times
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= 20 * MINUTE),
        "{times:?}"
    );
    // Only the one try reached Publora.
    thread::sleep(Duration::from_secs(2));
    assert_eq!(test.api.publora.sent_with(key).len(), 1);
    // The pace the member is shown: paused two hours, gaps doubled, at most 3 a day (nothing
    // went out in the 24 hours before, so the fewest a ceiling allows), one strike.
    let learned = pace();
    assert!(
        learned["pausedUntil"].as_i64().unwrap() >= before + LIMITED_FOR * 1000,
        "{learned}"
    );
    assert_eq!(
        (
            &learned["minGapMinutes"],
            &learned["maxGapMinutes"],
            &learned["mostADay"],
            &learned["strikes"]
        ),
        (&json!(20), &json!(40), &json!(3), &json!(1))
    );
}

/// A pace is the account's, not the member's: LinkedIn limits Jane's account, and her pace shows
/// it paused; choosing another account as her identity shows that one's pace (the base, never
/// limited), and choosing hers again shows it paused still.
fn keeps_a_pace_with_its_account(test: &Test) {
    let (jane, org, post, _) = set_up(test, "refuse-429-account");
    let settings_path = format!("/v1/orgs/{org}/me/settings");
    let limited = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS, "{limited:?}");
    let jane_pace = test.by(&jane).get(&settings_path).body["pace"].clone();
    assert!(jane_pace["pausedUntil"].is_number(), "{jane_pace}");
    assert_eq!(jane_pace["strikes"], 1);

    let as_tom = test
        .by(&jane)
        .put(&settings_path, json!({ "publoraPlatform": "linkedin-tom" }));
    assert_eq!(as_tom.status, StatusCode::OK, "{as_tom:?}");
    assert_eq!(
        as_tom.body["pace"],
        json!({ "pausedUntil": null, "minGapMinutes": 10, "maxGapMinutes": 20,
                "mostADay": null, "strikes": 0 }),
        "Tom's account was never limited"
    );

    let as_jane_again = test.by(&jane).put(
        &settings_path,
        json!({ "publoraPlatform": "linkedin-jane" }),
    );
    assert_eq!(
        as_jane_again.body["pace"], jane_pace,
        "her account's pause, kept with it"
    );
}

/// The cron's backstop sets each waiting org's alarm again and sends nothing itself: a reply
/// paced 10 to 20 minutes away is still waiting after it ran, and nothing reached Publora.
fn rearms_waiting_orgs_on_the_cron_without_sending_early(test: &Test) {
    let key = "key-cron";
    let (jane, org, _, comment) = set_up(test, key);
    let replied = test.by(&jane).schedule(
        &org,
        &comment,
        "",
        json!({ "reaction": null, "repost": false, "comment": "Thanks!" }),
    );
    assert_eq!(replied.status, StatusCode::OK, "{replied:?}");

    // As Cloudflare runs it every 10 minutes (wrangler.jsonc's `triggers`).
    let fired =
        reqwest::blocking::get(format!("{}/__scheduled?cron=*/10+*+*+*+*", test.api.base()))
            .expect("the cron fires");

    assert!(fired.status().is_success(), "{fired:?}");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        test.by(&jane).parts(&org, &comment),
        parts(&[("comment", "scheduled")])
    );
    assert!(
        test.api
            .publora
            .sent_with(key)
            .iter()
            .all(|sent| sent.path == "platform-connections")
    );
}

/// The time now, in milliseconds, as the API reads it, give or take the call.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

const MINUTE: i64 = 60 * 1000;

/// Until the org has a Publora key and the member a connection, nothing goes out: "Post now" is
/// refused, and what is scheduled waits. The connections to choose from are the org's
/// account's LinkedIn ones.
fn waits_until_publishing_is_set_up(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    test.by(&jane).scraped_items(&org, &lead, vec![post()]);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity(&org, "7001");
    let connections = format!("/v1/orgs/{org}/publora/connections");
    let like = json!({ "reaction": "like", "repost": false, "comment": null });

    let now = test
        .by(&jane)
        .schedule(&org, &post, "?now=true", like.clone());
    assert_eq!(now.status, StatusCode::CONFLICT, "{now:?}");
    assert_eq!(
        test.by(&jane).get(&connections).status,
        StatusCode::CONFLICT
    );
    let later = test.by(&jane).schedule(&org, &post, "", like);
    assert_eq!(later.status, StatusCode::OK, "{later:?}");

    let key = "key-set-up";
    test.by(&jane).publishing(&org, key);
    let listed = test.by(&jane).get(&connections);
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    let ids: Vec<String> = listed.body["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|connection| text(&connection["platformId"]))
        .collect();
    assert_eq!(ids, ["linkedin-jane"]);

    // Paced at least ten minutes away: set up now, it still waits its turn.
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[("reaction", "scheduled")])
    );
    assert!(
        test.api
            .publora
            .sent_with(key)
            .iter()
            .all(|sent| sent.path == "platform-connections")
    );
}

/// With the mocked Publora on, "Post now" makes each part through it, as one of its pretend
/// LinkedIn accounts, and records the engagements, while nothing reaches Publora, though the
/// org has a key saved.
fn posts_now_through_the_mocked_publora(test: &Test) {
    let key = "key-mocked";
    let (jane, org, post, _) = set_up(test, key);
    let mocked = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(mocked.status, StatusCode::OK, "{mocked:?}");
    let chosen = test.by(&jane).put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "publoraPlatform": "linkedin-mock-jane" }),
    );
    assert_eq!(chosen.status, StatusCode::OK, "{chosen:?}");

    let posted = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": true, "comment": "Well said!" }),
    );
    assert_eq!(posted.status, StatusCode::OK, "{posted:?}");

    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[
            ("reaction", "done"),
            ("repost", "done"),
            ("comment", "done")
        ])
    );
    let engagements = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/engagements"));
    let urns: Vec<String> = engagements.body["engagements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|engagement| engagement["linkedinUrn"].as_str().map(str::to_string))
        .collect();
    assert!(
        urns.iter().any(|urn| urn.starts_with("urn:li:comment:(")),
        "{engagements:?}"
    );
    assert!(
        urns.iter().any(|urn| urn.starts_with("urn:li:share:")),
        "{engagements:?}"
    );
    assert!(test.api.publora.sent_with(key).is_empty());
}

/// When Publora refuses the key a part goes through first (the publishing key, lapsed since its
/// last sync), the part goes through the next key reaching the member's identity, and the lapsed
/// key shows refused.
fn posts_through_the_next_key_when_publora_refuses_one(test: &Test) {
    let lapsed_key = "lapsed-fallthrough";
    let (jane, org, post, _) = set_up(test, lapsed_key);
    let agency_key = "key-fallthrough-agency";
    let added_key = test.by(&jane).post(
        &format!("/v1/orgs/{org}/publora/keys"),
        json!({ "name": "Agency", "key": agency_key }),
    );
    assert_eq!(added_key.status, StatusCode::CREATED, "{added_key:?}");

    let liked_post = test.by(&jane).schedule(
        &org,
        &post,
        "?now=true",
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(liked_post.status, StatusCode::OK, "{liked_post:?}");
    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[("reaction", "done")])
    );
    let sent_paths = |key: &str| -> Vec<String> {
        test.api
            .publora
            .sent_with(key)
            .into_iter()
            .map(|sent| format!("{} {}", sent.method, sent.path))
            .collect()
    };
    assert_eq!(
        sent_paths(lapsed_key),
        ["POST linkedin-reactions"],
        "tried first"
    );
    assert_eq!(
        sent_paths(agency_key),
        ["POST linkedin-reactions"],
        "then sent"
    );
    let listed_keys = test.by(&jane).get(&format!("/v1/orgs/{org}/publora/keys"));
    assert_eq!(
        listed_keys.body["keys"][0]["status"], "refused",
        "{listed_keys:?}"
    );
    assert_eq!(listed_keys.body["keys"][1]["status"], "working");
}

fn main() {
    support::people::run(
        13,
        &tests![
            posts_now_as_the_members_connection,
            posts_through_the_next_key_when_publora_refuses_one,
            cancels_a_failed_part_of_a_lead_given_to_another,
            retries_a_part_that_failed_in_passing,
            sends_a_retried_part_as_it_falls_due,
            queues_what_linkedin_limits_after_the_pause,
            keeps_a_pace_with_its_account,
            rearms_waiting_orgs_on_the_cron_without_sending_early,
            waits_until_publishing_is_set_up,
            posts_now_through_the_mocked_publora,
        ],
    );
}
