//! The review routes (src/review.rs), called over HTTP on the real build (packages/testing): a
//! member's review in its order, snoozing, waking, settling and archiving (an activity or its
//! lead), the org's feed every member reads,
//! what an activity shows, a member's proposals by status, and who may do what.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::collected::{activity, jane_collected, url};
use support::people::{As, Test, text};

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Reviewing {
    fn ids(&self, path: &str) -> Vec<String>;
    fn activity_id(&self, org: &str, id: &str) -> String;
    fn counts(&self, path: &str) -> Value;
}

impl Reviewing for As<'_> {
    /// The activities' LinkedIn ids (the end of their links) a list route answers, in order.
    fn ids(&self, path: &str) -> Vec<String> {
        let answer = self.get(path);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .map(linkedin_id)
            .collect()
    }

    /// The id of `org`'s activity of LinkedIn id `id`, from the feed.
    fn activity_id(&self, org: &str, id: &str) -> String {
        let feed = self.get(&format!("/v1/orgs/{org}/feed"));
        let found = feed.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .find(|activity| linkedin_id(activity) == id)
            .unwrap_or_else(|| panic!("{id} in the feed"));
        text(&found["id"])
    }

    fn counts(&self, path: &str) -> Value {
        let answer = self.get(path);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }
}

/// An activity's LinkedIn id: the end of its link, as `activity` makes it ("p1").
fn linkedin_id(activity: &Value) -> String {
    text(&activity["url"])
        .rsplit(':')
        .next()
        .expect("a link")
        .to_string()
}

/// The review lists the activities of one's own leads whose proposal is written, the most
/// important first, then newest first; a page at a time. One still being written is not in it.
fn lists_ones_review_most_important_first(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    test.by(&jane)
        .scraped(&org, &lead, &["p1", "p2", "p3", "c4", "p5"]);
    // p5 stays being written: its lease is taken, never answered.
    let levels = |link: &str| match link.rsplit(':').next() {
        Some("p1") => Some("high"),
        Some("p3") => Some("low"),
        Some("c4") => Some("high"),
        _ => None,
    };
    let writing = loop {
        let leased = test.by(&jane).lease(&org).expect("a proposal waits");
        if linkedin_id(&leased["activity"]) == "p5" {
            break leased;
        }
        let mut body = support::collected::written(&leased);
        if let Some(level) = levels(&text(&leased["activity"]["url"])) {
            body["importance"] = json!(level);
        }
        assert_eq!(
            test.by(&jane).answer(&org, &leased, body).status,
            StatusCode::OK
        );
    };
    test.by(&jane).write_all(&org, levels);
    assert_eq!(writing["proposal"]["status"], "writing");

    let review = format!("/v1/orgs/{org}/review");
    // High: c4 is newer than p1. Then the unranked p2, standing with medium, then the low p3.
    assert_eq!(test.by(&jane).ids(&review), ["c4", "p1", "p2", "p3"]);
    assert_eq!(
        test.by(&jane).counts(&format!("{review}/counts")),
        json!({ "high": 2, "medium": 1, "low": 1, "countByLeadTag": {} })
    );
    assert_eq!(
        test.by(&jane).ids(&format!("{review}?importance=medium")),
        ["p2"]
    );

    let first = test.by(&jane).get(&format!("{review}?limit=3"));
    assert_eq!(first.body["activities"].as_array().unwrap().len(), 3);
    let next = text(&first.body["next"]);
    let last = test.by(&jane).get(&format!("{review}?limit=3&from={next}"));
    assert_eq!(
        last.body["activities"]
            .as_array()
            .unwrap()
            .iter()
            .map(linkedin_id)
            .collect::<Vec<_>>(),
        ["p3"]
    );
    assert_eq!(last.body["next"], Value::Null);

    // The same page as cards, in one request: each activity with its proposal.
    let cards = test
        .by(&jane)
        .get(&format!("{review}/cards?limit=3&importance=high"));
    assert_eq!(cards.status, StatusCode::OK, "{cards:?}");
    let shown: Vec<String> = cards.body["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| linkedin_id(&card["activity"]))
        .collect();
    assert_eq!(shown, ["c4", "p1"]);
    assert_eq!(cards.body["cards"][0]["proposal"]["status"], "written");
    assert_eq!(cards.body["next"], Value::Null);
}

/// Snoozed, an activity leaves the review for the snoozed shelf until woken, or until its time
/// comes; settled, it leaves both, once.
fn snoozes_wakes_and_settles_an_activity(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let action = |name: &str, body: Value| {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/activities/{post}/{name}"), body)
    };
    let waiting = format!("/v1/orgs/{org}/review");
    let snoozed = format!("/v1/orgs/{org}/review?shelf=snoozed");
    let later = test.by(&jane).get(&waiting).body["activities"][0]["createdAt"]
        .as_i64()
        .unwrap()
        + 3_600_000;

    assert_eq!(action("wake", json!({})).status, StatusCode::CONFLICT);
    assert_eq!(
        action("snooze", json!({ "until": 1_000 })).status,
        StatusCode::BAD_REQUEST,
        "a moment past"
    );
    let snoozing = action("snooze", json!({ "until": later }));
    assert_eq!(snoozing.status, StatusCode::OK, "{snoozing:?}");
    assert_eq!(snoozing.body["snoozedUntil"], json!(later));
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert_eq!(test.by(&jane).ids(&snoozed), ["p1"]);
    assert_eq!(
        test.by(&jane)
            .counts(&format!("/v1/orgs/{org}/review/counts?shelf=snoozed")),
        json!({ "high": 0, "medium": 1, "low": 0, "countByLeadTag": {} })
    );

    assert_eq!(action("wake", json!({})).status, StatusCode::OK);
    // Both unranked, and done at the same moment: in either order.
    let mut woken = test.by(&jane).ids(&waiting);
    woken.sort();
    assert_eq!(woken, ["c1", "p1"]);

    let settled = action("settle", json!({}));
    assert_eq!(settled.status, StatusCode::OK);
    assert!(settled.body["settledAt"].as_i64().is_some());
    // Its card, flat beside the activity's own fields, which older desktops read alone.
    assert_eq!(settled.body["id"], json!(post));
    assert!(settled.body["proposal"].is_object(), "{settled:?}");
    assert!(settled.body["schedules"].is_array());
    assert!(settled.body["engagements"].is_array());
    assert!(settled.body["responses"].is_array());
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert!(test.by(&jane).ids(&snoozed).is_empty());
    assert_eq!(action("settle", json!({})).status, StatusCode::CONFLICT);
    assert_eq!(
        action("snooze", json!({ "until": later })).status,
        StatusCode::CONFLICT
    );
}

/// One request settles many of one's activities at once: those waiting of one importance, then
/// all the rest, a snoozed one left as it is; or some by id, on any shelf, another member's and
/// an unknown one passed over. Asked again, it settles none; more than 1,000 ids are refused.
fn settles_many_activities_at_once(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let omars = test.by(&omar).add_lead(&org, "omar-k");
    test.by(&omar).scraped(&org, &omars, &["p7"]);
    test.by(&jane)
        .write_all(&org, |link| link.ends_with("p1").then_some("low"));
    test.by(&omar).write_all(&org, |_| None);
    let settle = |by: &As, body: Value| {
        let answer = by.post(&format!("/v1/orgs/{org}/activities/settle"), body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        let mut ids: Vec<String> = answer.body["ids"]
            .as_array()
            .expect("the ids settled")
            .iter()
            .map(text)
            .collect();
        ids.sort();
        ids
    };
    let (post, comment, theirs) = (
        test.by(&jane).activity_id(&org, "p1"),
        test.by(&jane).activity_id(&org, "c1"),
        test.by(&jane).activity_id(&org, "p7"),
    );
    let waiting = format!("/v1/orgs/{org}/review");

    // The low p1 only; then the rest, all of it.
    let low = settle(
        &test.by(&jane),
        json!({ "from": "review", "importance": "low" }),
    );
    assert_eq!(low, [post.as_str()]);
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    let rest = settle(&test.by(&jane), json!({ "from": "review" }));
    assert_eq!(rest, [comment.as_str()]);
    assert!(test.by(&jane).ids(&waiting).is_empty());
    assert!(settle(&test.by(&jane), json!({ "from": "review" })).is_empty());
    // Omar's own review is untouched.
    assert_eq!(test.by(&omar).ids(&waiting), ["p7"]);

    // By id: Omar's snoozed p7 settles; Jane's settled one, and an unknown id, are passed over.
    let later = 4_102_444_800_000_i64;
    let snoozed = test.by(&omar).post(
        &format!("/v1/orgs/{org}/activities/{theirs}/snooze"),
        json!({ "until": later }),
    );
    assert_eq!(snoozed.status, StatusCode::OK, "{snoozed:?}");
    let by_id = json!({ "from": "ids", "ids": [theirs, post, "nope"] });
    assert!(
        settle(&test.by(&jane), by_id.clone()).is_empty(),
        "not hers"
    );
    assert_eq!(settle(&test.by(&omar), by_id), [theirs.as_str()]);
    assert!(
        test.by(&omar)
            .ids(&format!("{waiting}?shelf=snoozed"))
            .is_empty()
    );

    let too_many: Vec<String> = (0..1001).map(|n| n.to_string()).collect();
    for refused in [
        json!({ "from": "ids", "ids": too_many }),
        json!({ "from": "everything" }),
        json!({ "from": "review", "importance": "urgent" }),
    ] {
        assert_eq!(
            test.by(&jane)
                .post(
                    &format!("/v1/orgs/{org}/activities/settle"),
                    refused.clone()
                )
                .status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }
}

/// One request snoozes many of one's activities at once, as it settles them: those waiting of one
/// importance, or some by id, an unknown one passed over; again on one snoozed moves it. A
/// moment past is refused.
fn snoozes_many_activities_at_once(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane)
        .write_all(&org, |link| link.ends_with("p1").then_some("low"));
    let (post, comment) = (
        test.by(&jane).activity_id(&org, "p1"),
        test.by(&jane).activity_id(&org, "c1"),
    );
    let path = format!("/v1/orgs/{org}/activities/snooze");
    let snooze = |body: Value| {
        let answer = test.by(&jane).post(&path, body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["ids"]
            .as_array()
            .expect("the ids snoozed")
            .len()
    };
    let waiting = format!("/v1/orgs/{org}/review");
    let snoozed = format!("/v1/orgs/{org}/review?shelf=snoozed");
    let (later, latest) = (4_102_444_800_000_i64, 4_102_444_900_000_i64);

    let low = json!({ "from": "review", "importance": "low", "until": later });
    assert_eq!(snooze(low), 1);
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert_eq!(test.by(&jane).ids(&snoozed), ["p1"]);

    // By id: both, the snoozed p1 moved on; an unknown id passed over.
    let by_id = json!({ "from": "ids", "ids": [post, comment, "nope"], "until": latest });
    assert_eq!(snooze(by_id), 2);
    assert!(test.by(&jane).ids(&waiting).is_empty());
    let shelf = test.by(&jane).get(&snoozed);
    let untils: Vec<&Value> = shelf.body["activities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|activity| &activity["snoozedUntil"])
        .collect();
    assert_eq!(untils, [&json!(latest), &json!(latest)]);

    let past = json!({ "from": "review", "until": 1_000 });
    assert_eq!(
        test.by(&jane).post(&path, past).status,
        StatusCode::BAD_REQUEST
    );
}

/// One request archives many of one's activities at once, as it settles them: those waiting of one
/// importance, or some by id, one archived already and an unknown one passed over; asked again,
/// it archives none. Each leaves the review for the archived shelf.
fn archives_many_activities_at_once(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane)
        .write_all(&org, |link| link.ends_with("p1").then_some("low"));
    let (post, comment) = (
        test.by(&jane).activity_id(&org, "p1"),
        test.by(&jane).activity_id(&org, "c1"),
    );
    let path = format!("/v1/orgs/{org}/activities/archive");
    let archive = |body: Value| {
        let answer = test.by(&jane).post(&path, body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        let archived_ids: Vec<String> = answer.body["ids"]
            .as_array()
            .expect("the ids archived")
            .iter()
            .map(text)
            .collect();
        archived_ids
    };
    let waiting = format!("/v1/orgs/{org}/review");
    let archived = format!("/v1/orgs/{org}/review?shelf=archived");

    // The low p1 only.
    let low = archive(json!({ "from": "review", "importance": "low" }));
    assert_eq!(low, [post.as_str()]);
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert_eq!(test.by(&jane).ids(&archived), ["p1"]);

    // By id: c1 archives; p1, archived already, and an unknown id are passed over.
    let by_id = archive(json!({ "from": "ids", "ids": [post, comment, "nope"] }));
    assert_eq!(by_id, [comment.as_str()]);
    assert!(test.by(&jane).ids(&waiting).is_empty());
    let mut shelved = test.by(&jane).ids(&archived);
    shelved.sort();
    assert_eq!(shelved, ["c1", "p1"]);
    assert!(archive(json!({ "from": "review" })).is_empty());
}

/// Archived, an activity leaves the review (snoozed or not) for the archived shelf, staying in
/// the feed; unarchived, it waits again; deleted, it is in no list, and none of it can be undone.
fn archives_unarchives_and_deletes_an_activity(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let action = |name: &str, body: Value| {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/activities/{post}/{name}"), body)
    };
    let waiting = format!("/v1/orgs/{org}/review");
    let snoozed = format!("/v1/orgs/{org}/review?shelf=snoozed");
    let archived = format!("/v1/orgs/{org}/review?shelf=archived");
    let feed = format!("/v1/orgs/{org}/feed");

    // Snoozed first: archiving takes it off Snoozed too.
    let later = 4_102_444_800_000_i64;
    assert_eq!(
        action("snooze", json!({ "until": later })).status,
        StatusCode::OK
    );
    assert_eq!(action("unarchive", json!({})).status, StatusCode::CONFLICT);
    let archiving = action("archive", json!({}));
    assert_eq!(archiving.status, StatusCode::OK, "{archiving:?}");
    assert!(archiving.body["archivedAt"].is_i64());
    assert_eq!(action("archive", json!({})).status, StatusCode::CONFLICT);
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert!(test.by(&jane).ids(&snoozed).is_empty());
    assert_eq!(test.by(&jane).ids(&archived), ["p1"]);
    assert_eq!(
        test.by(&jane)
            .counts(&format!("/v1/orgs/{org}/review/counts?shelf=archived")),
        json!({ "high": 0, "medium": 1, "low": 0, "countByLeadTag": {} })
    );
    assert!(test.by(&jane).ids(&feed).contains(&"p1".to_string()));

    // Unarchived, it waits again, its snooze dropped.
    let back = action("unarchive", json!({}));
    assert_eq!(back.status, StatusCode::OK, "{back:?}");
    assert_eq!(back.body["snoozedUntil"], Value::Null);
    assert!(test.by(&jane).ids(&archived).is_empty());
    let mut woken = test.by(&jane).ids(&waiting);
    woken.sort();
    assert_eq!(woken, ["c1", "p1"]);

    // Deleted from the archive, it is in no list, its lead's page either.
    action("archive", json!({}));
    assert_eq!(action("remove", json!({})).status, StatusCode::OK);
    assert!(test.by(&jane).ids(&archived).is_empty());
    assert_eq!(test.by(&jane).ids(&waiting), ["c1"]);
    assert!(!test.by(&jane).ids(&feed).contains(&"p1".to_string()));
    for name in ["remove", "unarchive", "archive"] {
        assert_eq!(
            action(name, json!({})).status,
            StatusCode::CONFLICT,
            "{name}"
        );
    }
}

/// An archived lead is out of runs and its activities out of the review, archived ones too;
/// unarchived, both are back.
fn archiving_a_lead_takes_it_out_of_runs_and_the_review(test: &Test) {
    let (jane, org, lead) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let review = format!("/v1/orgs/{org}/review");
    let leads_to_check = format!("/v1/orgs/{org}/runs/candidates");
    let leads = |action: &str| {
        let answer = test.by(&jane).post(
            &format!("/v1/orgs/{org}/leads/{action}"),
            json!({ "leads": [lead] }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    };

    leads("archive");
    assert!(test.by(&jane).ids(&review).is_empty());
    let planned = test.by(&jane).get(&leads_to_check).body["leads"].clone();
    assert_eq!(planned, json!([]));

    leads("unarchive");
    assert_eq!(test.by(&jane).ids(&review).len(), 2);
    let planned = test.by(&jane).get(&leads_to_check).body["leads"].clone();
    assert_eq!(planned[0]["leadId"], json!(lead));
}

/// Every member reads the org's feed, everything collected of everyone's leads, narrowed by
/// kind, leads and importance; each reviews only their own leads' activities.
fn shows_the_orgs_feed_to_every_member(test: &Test) {
    let (jane, org, janes) = jane_collected(test);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let omars = test.by(&omar).add_lead(&org, "omar-k");
    test.by(&omar).scraped(&org, &omars, &["p7"]);
    test.by(&jane)
        .write_all(&org, |link| link.ends_with("p1").then_some("high"));
    test.by(&omar).write_all(&org, |_| Some("low"));

    let feed = format!("/v1/orgs/{org}/feed");
    let mut everything = test.by(&omar).ids(&feed);
    everything.sort();
    assert_eq!(everything, ["c1", "p1", "p7", "r1"]);
    let mut posts = test.by(&omar).ids(&format!("{feed}?kind=post"));
    posts.sort();
    assert_eq!(posts, ["p1", "p7"]);
    let mut janes_only = test.by(&omar).ids(&format!("{feed}?leads={janes}"));
    janes_only.sort();
    assert_eq!(janes_only, ["c1", "p1", "r1"]);
    assert_eq!(
        test.by(&omar).ids(&format!("{feed}?importance=high")),
        ["p1"]
    );
    assert_eq!(
        test.by(&omar).counts(&format!("{feed}/counts")),
        json!({ "high": 1, "medium": 2, "low": 1 })
    );
    assert_eq!(
        test.by(&omar)
            .counts(&format!("{feed}/counts?kind=post&leads={omars},{janes}")),
        json!({ "high": 1, "medium": 0, "low": 1 })
    );
    for refused in ["?kind=Post", "?importance=urgent", "?limit=0"] {
        assert_eq!(
            test.by(&omar).get(&format!("{feed}{refused}")).status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }

    assert_eq!(
        test.by(&omar).ids(&format!("/v1/orgs/{org}/review")),
        ["p7"]
    );
    let mut theirs = test.by(&jane).ids(&format!("/v1/orgs/{org}/review"));
    theirs.sort();
    assert_eq!(theirs, ["c1", "p1"]);
}

/// An activity shows its lead and the lead's tags, its proposal, its own tags, and what its post
/// shows besides its text, without the images whose links have expired.
fn shows_an_activity_with_its_lead_proposal_and_media(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let fresh = "https://media.licdn.com/dms/image/a/0?e=4102444800&v=beta";
    let expired = "https://media.licdn.com/dms/image/b/0?e=1000000000&v=beta";
    let mut post = activity("p1");
    post["raw"] = json!({
        "id": "p1",
        "postImages": [{ "url": fresh, "width": 800, "height": 600 }, { "url": expired }],
        "article": { "title": "Physical AI explained", "subtitle": "youtube.com",
                     "link": "https://youtu.be/x", "image": { "url": expired } },
    });
    test.by(&jane).scraped_items(&org, &lead, vec![post]);
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/tags"),
        json!({ "name": "Hiring", "description": "A job they share." }),
    );
    let leased = test.by(&jane).lease(&org).expect("the post's proposal");
    let mut body = support::collected::written(&leased);
    body["tagIds"] = json!([tag.body["id"]]);
    assert_eq!(
        test.by(&jane).answer(&org, &leased, body).status,
        StatusCode::OK
    );
    let id = test.by(&jane).activity_id(&org, "p1");
    // The lead's own tag, from the org's lead tags, apart from the activity's.
    let founder = test.by(&jane).post(
        &format!("/v1/orgs/{org}/lead-tags"),
        json!({ "name": "Founder", "description": "Started the company they run." }),
    );
    let lead_tagged = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/{lead}/tags"),
        json!({ "tagIds": [founder.body["id"]] }),
    );
    assert_eq!(lead_tagged.status, StatusCode::OK, "{lead_tagged:?}");

    let shown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{id}"));

    assert_eq!(shown.status, StatusCode::OK, "{shown:?}");
    let activity = &shown.body;
    assert_eq!(activity["leadId"], json!(lead));
    assert_eq!(activity["leadUrl"], "https://www.linkedin.com/in/jane-doe");
    assert_eq!(activity["ownerId"], json!(jane.id));
    assert_eq!(activity["url"], json!(url("p1")));
    assert_eq!(activity["tags"], json!(["Hiring"]));
    assert_eq!(activity["leadTags"], json!(["Founder"]));
    assert_eq!(activity["proposalId"], leased["proposal"]["id"]);
    assert_eq!(activity["proposalStatus"], "written");
    assert_eq!(activity["summary"], "منشور عن التوظيف.");
    assert_eq!(
        activity["media"],
        json!({
            "images": [{ "kind": "photo", "url": fresh, "width": 800, "height": 600 }],
            "card": { "kind": "article", "title": "Physical AI explained",
                      "subtitle": "youtube.com", "url": "https://youtu.be/x", "image": null },
        })
    );
}

/// A member lists their proposals by status, the oldest first, and counts them; a failed one
/// whose activity they settled no longer waits on anything.
fn lists_ones_proposals_by_status(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let list = |status: &str| -> Vec<String> {
        let answer = test
            .by(&jane)
            .get(&format!("/v1/orgs/{org}/proposals?status={status}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|proposal| text(&proposal["kind"]))
            .collect()
    };
    let count = |status: &str| {
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/proposals/count?status={status}"))
            .body["count"]
            .clone()
    };

    assert_eq!(list("writing").len(), 2);
    assert_eq!(count("writing"), json!(2));
    let page = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals?status=writing"))
        .body;
    let answered: Vec<&Value> = page["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|proposal| &proposal["activityId"])
        .collect();
    let with: Vec<&Value> = page["activities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|activity| &activity["id"])
        .collect();
    assert!(
        answered.iter().all(|id| with.contains(id)),
        "each proposal's activity comes with the page"
    );
    let leased = test.by(&jane).lease_kind(&org, "comment");
    let id = text(&leased["proposal"]["id"]);
    let failed = test.by(&jane).post(
        &format!("/v1/orgs/{org}/proposals/{id}/fail"),
        json!({ "lease": leased["lease"], "error": "Claude timed out" }),
    );
    assert_eq!(failed.status, StatusCode::OK);
    assert_eq!(list("failed"), ["comment"]);
    assert_eq!(list("writing"), ["reply"]);

    let post = test.by(&jane).activity_id(&org, "p1");
    let settled = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/{post}/settle"),
        json!({}),
    );
    assert_eq!(settled.status, StatusCode::OK);
    assert!(list("failed").is_empty());
    assert_eq!(count("failed"), json!(0));
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/proposals?status=sent"))
            .status,
        StatusCode::BAD_REQUEST
    );
}

/// Any member reads an activity; only its lead's owner settles, snoozes, wakes, archives,
/// unarchives or deletes it. Outside
/// the org, none of it exists.
fn keeps_an_activity_to_its_leads_owner(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let omar = test.person("omar");
    let lina = test.person("lina");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let post = test.by(&jane).activity_id(&org, "p1");
    let path = |action: &str| format!("/v1/orgs/{org}/activities/{post}/{action}");

    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/activities/{post}"))
            .status,
        StatusCode::OK
    );
    for action in ["settle", "wake", "archive", "unarchive", "remove"] {
        assert_eq!(
            test.by(&omar).post(&path(action), json!({})).status,
            StatusCode::FORBIDDEN,
            "{action}"
        );
    }
    assert_eq!(
        test.by(&omar)
            .post(&path("snooze"), json!({ "until": 4_102_444_800_000_i64 }))
            .status,
        StatusCode::FORBIDDEN
    );

    let outside = [
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/activities/{post}")),
        test.by(&lina).post(&path("settle"), json!({})),
        test.by(&lina).get(&format!("/v1/orgs/{org}/review")),
        test.by(&lina).get(&format!("/v1/orgs/{org}/feed")),
        test.by(&lina).get(&format!("/v1/orgs/{org}/proposals")),
    ];
    for answer in outside {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

/// A page of activities as cards, in the order asked: each with its proposal and the user's own
/// engagements; an unknown id left out, and more than 100 refused.
fn shows_activities_as_cards_in_the_order_asked(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    test.by(&jane).write_all(&org, |_| None);
    let post = test.by(&jane).activity_id(&org, "p1");
    let comment = test.by(&jane).activity_id(&org, "c1");
    let liked = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/{post}/engagements"),
        json!({ "made": { "part": "reaction", "reaction": "like" }, "source": "manual" }),
    );
    assert_eq!(liked.status, StatusCode::OK, "{liked:?}");

    let answer = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/cards"),
        json!({ "ids": [comment, "nope", post] }),
    );
    let too_many: Vec<String> = (0..101).map(|n| n.to_string()).collect();
    let refused = test.by(&jane).post(
        &format!("/v1/orgs/{org}/activities/cards"),
        json!({ "ids": too_many }),
    );

    assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    let cards = answer.body["cards"].as_array().unwrap();
    let ids: Vec<&Value> = cards.iter().map(|card| &card["activity"]["id"]).collect();
    assert_eq!(ids, [&json!(comment), &json!(post)]);
    assert_eq!(cards[0]["proposal"]["kind"], "reply");
    assert_eq!(cards[1]["engagements"][0]["reaction"], "like");
    assert_eq!(cards[1]["schedules"], json!([]));
    assert_eq!(cards[1]["responses"], json!([]));
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

/// The lead's owner sets how much an activity matters and its tags, over what Claude judged;
/// another member may not, and a tag not the org's is refused, changing nothing. Its Apify item
/// reads back as collected.
fn sets_an_activitys_importance_and_tags_as_its_owner(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let post = test.by(&jane).activity_id(&org, "p1");
    let path = |action: &str| format!("/v1/orgs/{org}/activities/{post}/{action}");
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/tags"),
        json!({ "name": "Hiring", "description": "A job they share." }),
    );
    let tag = text(&tag.body["id"]);

    let ranked = test
        .by(&jane)
        .put(&path("importance"), json!({ "importance": "high" }));
    let tagged = test
        .by(&jane)
        .put(&path("tags"), json!({ "tagIds": [tag] }));
    let unknown = test
        .by(&jane)
        .put(&path("tags"), json!({ "tagIds": ["nope"] }));
    let theirs = test
        .by(&omar)
        .put(&path("importance"), json!({ "importance": "low" }));
    let raw = test.by(&omar).get(&path("raw"));

    assert_eq!(ranked.body["importance"], "high", "{ranked:?}");
    assert_eq!(tagged.body["tags"], json!(["Hiring"]), "{tagged:?}");
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    assert_eq!(theirs.status, StatusCode::FORBIDDEN);
    assert_eq!(raw.body, json!({ "id": "p1" }));
    let untagged = test.by(&jane).put(&path("tags"), json!({ "tagIds": [] }));
    assert_eq!(untagged.body["tags"], json!([]));
}

/// The review narrows to several levels at once, and to the leads tagged with any of some lead
/// tags; its counts count each filter's choices under the other filter only, as a filter menu
/// does. A level that isn't one is refused.
fn filters_the_review_by_levels_and_lead_tags(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let tagged_lead = test.by(&jane).add_lead(&org, "jane-doe");
    let untagged_lead = test.by(&jane).add_lead(&org, "omar-ali");
    test.by(&jane).scraped(&org, &tagged_lead, &["p1", "p2"]);
    test.by(&jane).scraped(&org, &untagged_lead, &["p3", "p4"]);
    test.by(&jane)
        .write_all(&org, |link| match link.rsplit(':').next() {
            Some("p1") | Some("p3") => Some("high"),
            Some("p2") => Some("low"),
            _ => None,
        });
    let founder = test.by(&jane).post(
        &format!("/v1/orgs/{org}/lead-tags"),
        json!({ "name": "Founder", "description": "Started the company they run." }),
    );
    let founder = text(&founder.body["id"]);
    let tagging = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/{tagged_lead}/tags"),
        json!({ "tagIds": [founder] }),
    );
    assert_eq!(tagging.status, StatusCode::OK, "{tagging:?}");
    let review = format!("/v1/orgs/{org}/review");
    // The ids a filtered review lists, sorted, as two of the same level keep no set order here.
    let sorted_ids = |query: &str| {
        let mut ids = test.by(&jane).ids(&format!("{review}?{query}"));
        ids.sort();
        ids
    };

    assert_eq!(sorted_ids("importance=high,low"), ["p1", "p2", "p3"]);
    assert_eq!(sorted_ids(&format!("leadTags={founder}")), ["p1", "p2"]);
    assert_eq!(
        sorted_ids(&format!("importance=high&leadTags={founder}")),
        ["p1"]
    );
    assert_eq!(
        test.by(&jane)
            .counts(&format!("{review}/counts?leadTags={founder}")),
        json!({ "high": 1, "medium": 0, "low": 1, "countByLeadTag": { founder.as_str(): 2 } })
    );
    assert_eq!(
        test.by(&jane)
            .counts(&format!("{review}/counts?importance=high")),
        json!({ "high": 2, "medium": 1, "low": 1, "countByLeadTag": { founder.as_str(): 1 } })
    );
    assert_eq!(
        test.by(&jane)
            .get(&format!("{review}?importance=huge"))
            .status,
        StatusCode::BAD_REQUEST
    );
}

fn main() {
    support::people::run(
        5,
        &tests![
            lists_ones_review_most_important_first,
            snoozes_wakes_and_settles_an_activity,
            settles_many_activities_at_once,
            snoozes_many_activities_at_once,
            archives_many_activities_at_once,
            archives_unarchives_and_deletes_an_activity,
            archiving_a_lead_takes_it_out_of_runs_and_the_review,
            shows_the_orgs_feed_to_every_member,
            shows_an_activity_with_its_lead_proposal_and_media,
            lists_ones_proposals_by_status,
            keeps_an_activity_to_its_leads_owner,
            shows_activities_as_cards_in_the_order_asked,
            sets_an_activitys_importance_and_tags_as_its_owner,
            filters_the_review_by_levels_and_lead_tags,
        ],
    );
}
