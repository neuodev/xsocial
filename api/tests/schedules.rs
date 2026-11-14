//! The schedules routes (src/schedules.rs), called over HTTP on the real build (packages/testing):
//! scheduling what a lead's owner chose, paced in their time zone, listing, counting and
//! cancelling it, what the app plans on its own as the writer answers, and what making a part by
//! hand cancels.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting. Nothing is sent: the publisher comes with the org's Durable Object.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::Answer;
use support::collected::{jane_collected, url, written};
use support::people::{As, Test, text};

/// The shortest gap between two parts, as `xsocial_core::pacing::MIN_GAP`.
const MIN_GAP: i64 = 10 * 60 * 1000;

/// The longest gap between two parts, as `xsocial_core::pacing::MAX_GAP`.
const MAX_GAP: i64 = 20 * 60 * 1000;

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Scheduling {
    fn activity_id(&self, org: &str, id: &str) -> String;
    fn schedule(&self, org: &str, activity: &str, engage: Value) -> Answer;
    fn parts(&self, org: &str, activity: &str) -> Vec<(String, String)>;
    fn settings(&self, org: &str, change: Value);
}

impl Scheduling for As<'_> {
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

    fn schedule(&self, org: &str, activity: &str, engage: Value) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/activities/{activity}/schedules"),
            engage,
        )
    }

    /// The user's schedules of `activity`'s proposal, as `(part, status)`, the earliest first.
    fn parts(&self, org: &str, activity: &str) -> Vec<(String, String)> {
        let answer = self.get(&format!("/v1/orgs/{org}/activities/{activity}/schedules"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["schedules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|schedule| (text(&schedule["part"]), text(&schedule["status"])))
            .collect()
    }

    fn settings(&self, org: &str, change: Value) {
        let answer = self.put(&format!("/v1/orgs/{org}/me/settings"), change);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    }
}

/// The time now, in milliseconds, as the API reads it, give or take the call.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn parts(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(part, status)| (part.to_string(), status.to_string()))
        .collect()
}

/// What the owner chose goes out one part after another, each a gap after the one before, at
/// any hour where they are; choosing it again schedules nothing new.
fn schedules_what_the_owner_chose_paced_at_any_hour(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    // Kiritimati is 14 hours ahead of UTC, so it is often night there while the test runs.
    test.by(&jane)
        .settings(&org, json!({ "timeZone": "Pacific/Kiritimati" }));
    let post = test.by(&jane).activity_id(&org, "p1");
    let before = now();

    let scheduled = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": true, "comment": " Nice! " }),
    );

    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    let schedules = scheduled.body["schedules"].as_array().unwrap().clone();
    let shown: Vec<(String, String)> = schedules
        .iter()
        .map(|schedule| (text(&schedule["part"]), text(&schedule["status"])))
        .collect();
    assert_eq!(
        shown,
        parts(&[
            ("reaction", "scheduled"),
            ("repost", "scheduled"),
            ("comment", "scheduled")
        ])
    );
    assert_eq!(schedules[0]["reaction"], "like");
    assert_eq!(schedules[2]["text"], "Nice!");
    let due: Vec<i64> = schedules
        .iter()
        .map(|schedule| schedule["dueAt"].as_i64().unwrap())
        .collect();
    assert!(due[0] >= before + MIN_GAP, "{due:?}");
    assert!(
        due.windows(2).all(|pair| pair[1] - pair[0] >= MIN_GAP),
        "{due:?}"
    );
    // The first goes a gap after now, never moved to a morning: within 20 minutes of the call,
    // give or take it.
    assert!(due[0] <= now() + MAX_GAP, "{due:?}");

    let again = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(again.status, StatusCode::CONFLICT, "{again:?}");
    assert_eq!(again.error(), "All of it is scheduled already.");

    // The page of the queue, with the activity it engages with; counted the same way.
    let page = test.by(&jane).get(&format!("/v1/orgs/{org}/schedules"));
    assert_eq!(page.body["schedules"].as_array().unwrap().len(), 3);
    assert_eq!(page.body["schedules"][0]["dueAt"], json!(due[0]));
    assert_eq!(page.body["activities"][0]["id"], json!(post));
    assert_eq!(page.body["next"], Value::Null);
    let first = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/schedules?limit=1"));
    assert_eq!(first.body["next"], schedules[1]["id"]);
    let count = |query: &str| {
        let answer = test
            .by(&jane)
            .get(&format!("/v1/orgs/{org}/schedules/count{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{query}: {answer:?}");
        answer.body["count"].clone()
    };
    assert_eq!(count(""), 3);
    assert_eq!(count("?status=failed,done"), 0);
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/schedules?status=late"))
            .status,
        StatusCode::BAD_REQUEST
    );
}

/// What cannot go out is refused with why: a reaction on a lead's comment, an empty comment,
/// nothing at all, a time zone that is not one; nothing proposed yet, or scheduling off.
fn refuses_what_cannot_be_sent(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let reaction = test.by(&jane).activity_id(&org, "r1");
    let refused = test.by(&jane).schedule(
        &org,
        &reaction,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(refused.status, StatusCode::CONFLICT, "nothing proposed");

    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let comment = test.by(&jane).activity_id(&org, "c1");
    let schedule = |activity: &str, engage: Value| test.by(&jane).schedule(&org, activity, engage);
    for (activity, engage) in [
        (
            &comment,
            json!({ "reaction": "like", "repost": false, "comment": null }),
        ),
        (
            &post,
            json!({ "reaction": null, "repost": false, "comment": "  " }),
        ),
        (
            &post,
            json!({ "reaction": null, "repost": false, "comment": null }),
        ),
        (&post, json!({ "reaction": "wow", "repost": false })),
    ] {
        assert_eq!(
            schedule(activity, engage.clone()).status,
            StatusCode::BAD_REQUEST,
            "{engage}"
        );
    }
    let reply = schedule(
        &comment,
        json!({ "reaction": null, "repost": false, "comment": "Thanks!" }),
    );
    assert_eq!(reply.status, StatusCode::OK, "a reply to a comment");

    let bad_zone = test.by(&jane).put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "timeZone": "Mars/Olympus" }),
    );
    assert_eq!(bad_zone.status, StatusCode::BAD_REQUEST);

    test.by(&jane)
        .settings(&org, json!({ "scheduling": false }));
    let off = schedule(
        &post,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(off.status, StatusCode::CONFLICT, "scheduling is off");
}

/// Only a lead's owner schedules on its activities, and each member's schedules are their own:
/// another member cannot see, cancel or retry them, and anyone outside the org finds nothing.
fn keeps_each_members_schedules_their_own(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let scheduled = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    let id = text(&scheduled.body["schedules"][0]["id"]);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);

    let theirs = test.by(&omar).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(theirs.status, StatusCode::FORBIDDEN);
    assert!(test.by(&omar).parts(&org, &post).is_empty());
    let page = test.by(&omar).get(&format!("/v1/orgs/{org}/schedules"));
    assert_eq!(page.body["schedules"], json!([]));
    for action in ["cancel", "retry"] {
        let answer = test.by(&omar).post(
            &format!("/v1/orgs/{org}/schedules/{id}/{action}"),
            json!({}),
        );
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{action}");
    }

    let lina = test.person("lina");
    assert_eq!(
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/schedules"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// A part still waiting can be cancelled, once; only a failed one is retried. Making a part by
/// hand cancels what of it was waiting, and leaves the other parts as they were.
fn cancels_what_waits_and_what_was_made_by_hand(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let scheduled = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": true, "comment": "Nice!" }),
    );
    let repost = text(&scheduled.body["schedules"][1]["id"]);
    let act = |action: &str| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/schedules/{repost}/{action}"),
            json!({}),
        )
    };

    let cancelled = act("cancel");
    assert_eq!(cancelled.status, StatusCode::OK, "{cancelled:?}");
    assert_eq!(cancelled.body["schedules"][1]["status"], "cancelled");
    assert_eq!(act("cancel").status, StatusCode::CONFLICT, "once");
    let retried = act("retry");
    assert_eq!(retried.status, StatusCode::CONFLICT);
    assert_eq!(
        retried.error(),
        "Only a schedule that failed can be retried."
    );

    let liked = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/{post}/engagements"),
        json!({ "made": { "part": "reaction", "reaction": "celebrate" }, "source": "manual" }),
    );
    assert_eq!(liked.status, StatusCode::OK, "{liked:?}");

    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[
            ("reaction", "cancelled"),
            ("repost", "cancelled"),
            ("comment", "scheduled")
        ])
    );
}

/// One request cancels many of one's schedules still waiting: some by id, an unknown one passed
/// over, then all the rest; another member's request leaves them be. Asked again, it cancels
/// none; more than 1,000 ids are refused.
fn cancels_many_schedules_at_once(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let scheduled = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": true, "comment": "Nice!" }),
    );
    let id = |at: usize| text(&scheduled.body["schedules"][at]["id"]);
    let (reaction, repost, comment) = (id(0), id(1), id(2));
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let cancel = |by: &As, body: Value| {
        let answer = by.post(&format!("/v1/orgs/{org}/schedules/cancel"), body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        let mut ids: Vec<String> = answer.body["ids"]
            .as_array()
            .expect("the ids cancelled")
            .iter()
            .map(text)
            .collect();
        ids.sort();
        ids
    };

    let by_id = cancel(
        &test.by(&jane),
        json!({ "from": "ids", "ids": [reaction, "nope"] }),
    );
    assert_eq!(by_id, [reaction.as_str()]);
    assert!(cancel(&test.by(&omar), json!({ "from": "all" })).is_empty());
    let mut rest = vec![repost, comment];
    rest.sort();
    assert_eq!(cancel(&test.by(&jane), json!({ "from": "all" })), rest);
    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[
            ("reaction", "cancelled"),
            ("repost", "cancelled"),
            ("comment", "cancelled")
        ])
    );
    assert!(cancel(&test.by(&jane), json!({ "from": "all" })).is_empty());

    let too_many: Vec<String> = (0..1001).map(|n| n.to_string()).collect();
    for refused in [
        json!({ "from": "ids", "ids": too_many }),
        json!({ "from": "everything" }),
    ] {
        assert_eq!(
            test.by(&jane)
                .post(&format!("/v1/orgs/{org}/schedules/cancel"), refused.clone())
                .status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }
}

/// As the writer answers a post, the app schedules on its own what Claude suggests, of what the
/// owner turned on: the reaction, and the repost; never a comment, and nothing for a reply or
/// while scheduling is off.
fn plans_reactions_and_reposts_on_its_own(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane)
        .settings(&org, json!({ "autoReact": true, "autoRepost": true }));
    let (post, reply) = test.by(&jane).lease_both(&org);
    let mut answer = written(&post);
    answer["suggestion"] =
        json!({ "reaction": "insightful", "action": "repost", "reason": "Useful." });

    assert_eq!(
        test.by(&jane).answer(&org, &post, answer).status,
        StatusCode::OK
    );
    assert_eq!(
        test.by(&jane).answer(&org, &reply, written(&reply)).status,
        StatusCode::OK
    );

    let activity = text(&post["activity"]["id"]);
    assert_eq!(
        test.by(&jane).parts(&org, &activity),
        parts(&[("reaction", "scheduled"), ("repost", "scheduled")])
    );
    let schedules = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{activity}/schedules"));
    assert_eq!(schedules.body["schedules"][0]["reaction"], "insightful");
    let comment = text(&reply["activity"]["id"]);
    assert!(test.by(&jane).parts(&org, &comment).is_empty());
    let facts = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/analytics/engagement?since=0"));
    let scheduled: Vec<&Value> = facts.body["collected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|activity| &activity["scheduled"])
        .filter(|scheduled| **scheduled == json!(true))
        .collect();
    assert_eq!(scheduled.len(), 1, "the post has parts waiting");

    // With scheduling off, a post written next plans nothing.
    test.by(&jane)
        .settings(&org, json!({ "scheduling": false }));
    let lead = test.by(&jane).add_lead(&org, "john-roe");
    test.by(&jane).scraped(&org, &lead, &["p7"]);
    test.by(&jane).write_all(&org, |_| None);
    let quiet = test.by(&jane).activity_id(&org, "p7");
    assert!(test.by(&jane).parts(&org, &quiet).is_empty());
}

/// A lead given to another member takes its engagements and proposals with it: what the previous
/// owner had waiting on it is cancelled, never to go out as them, and its proposals not yet
/// settled go back to be written by the new owner's writer, in their voice.
fn gives_a_leads_engagements_and_proposals_to_its_new_owner(test: &Test) {
    let (jane, org, lead) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let liked_post = test.by(&jane).schedule(
        &org,
        &post,
        json!({ "reaction": "like", "repost": false, "comment": null }),
    );
    assert_eq!(liked_post.status, StatusCode::OK, "{liked_post:?}");
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);

    let reassigned = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/owner"),
        json!({ "leads": [lead], "owner": omar.id }),
    );
    assert_eq!(reassigned.status, StatusCode::OK, "{reassigned:?}");
    assert_eq!(reassigned.body["assigned"], 1);

    assert_eq!(
        test.by(&jane).parts(&org, &post),
        parts(&[("reaction", "cancelled")]),
        "never sent as Jane"
    );
    let lease_path = format!("/v1/orgs/{org}/proposals/lease");
    let omars_lease = test.by(&omar).post(&lease_path, json!({}));
    assert_eq!(
        omars_lease.status,
        StatusCode::OK,
        "Omar's writer writes it again: {omars_lease:?}"
    );
    assert_eq!(
        test.by(&jane).post(&lease_path, json!({})).status,
        StatusCode::NO_CONTENT,
        "Jane's has nothing to write"
    );
}

fn main() {
    support::people::run(
        11,
        &tests![
            schedules_what_the_owner_chose_paced_at_any_hour,
            refuses_what_cannot_be_sent,
            keeps_each_members_schedules_their_own,
            gives_a_leads_engagements_and_proposals_to_its_new_owner,
            cancels_what_waits_and_what_was_made_by_hand,
            cancels_many_schedules_at_once,
            plans_reactions_and_reposts_on_its_own,
        ],
    );
}
