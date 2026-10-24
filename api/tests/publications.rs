//! The publication routes (src/publications.rs), over HTTP on the real build (packages/testing),
//! against a stand-in of Publora (packages/testing/src/publora.rs), never Publora: drafts kept in
//! Publora with what it has no place for kept here, the library's files put into them, changed,
//! listed a page at a time, scheduled, published, unscheduled and deleted; and the same on the
//! pretend Publora, which the API keeps itself.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), and gives its org a
//! Publora key of its own, so the tests run at once without meeting, and each reads back only
//! what was sent with its key.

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

/// Uploads a file of `mime` named `name` to the org's library, as a reference; its id.
fn upload(by: &As<'_>, org: &str, name: &str, mime: &str) -> String {
    let answer = by.upload(
        &format!("/v1/orgs/{org}/assets?name={name}&purpose=content"),
        mime,
        vec![1, 2, 3],
    );
    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    text(&answer.body["id"])
}

/// A member drafts a publication from an idea and a ref, tagged, with a photo of the library,
/// for LinkedIn and X: Publora has it, its file put in by a pre-signed address, and the API knows
/// its idea, ref, tag and which file its medium is. They change its text, channels and first
/// comment, put a PDF in and take it off, and list it; once it went out, it can't be changed.
/// Deleting it deletes it in Publora and forgets it here.
fn drafts_changes_and_deletes_a_publication(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let key = "key-drafts";
    save_key(&test.by(&jane), &org, key);
    let publications = format!("/v1/orgs/{org}/publications");
    let photo = upload(&test.by(&jane), &org, "team.png", "image/png");
    let deck = upload(&test.by(&jane), &org, "deck.pdf", "application/pdf");
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/content-tags"),
        json!({ "name": "Hiring" }),
    );
    let tag = text(&tag.body["id"]);
    let quote = test.by(&jane).post(
        &format!("/v1/orgs/{org}/refs/add"),
        json!({ "texts": [{ "text": "Hire slowly" }] }),
    );
    let quote = text(&quote.body["refs"][0]["id"]);

    // Drafted: in Publora, its photo put in, and what Publora has no place for kept here.
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring is a team sport.", "channels": ["linkedin-jane", "twitter-jane"],
                "firstComment": " The guide: https://acme.com ", "refIds": [quote],
                "tagIds": [tag], "assetIds": [photo] }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let draft = &drafted.body;
    let id = text(&draft["id"]);
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["content"], "Hiring is a team sport.");
    assert_eq!(draft["channels"], json!(["linkedin-jane", "twitter-jane"]));
    assert_eq!(draft["firstComment"], "The guide: https://acme.com");
    assert_eq!(draft["scheduledAt"], Value::Null);
    assert_eq!(draft["refIds"], json!([quote]));
    assert_eq!(draft["tags"][0]["name"], "Hiring");
    assert_eq!(draft["createdBy"], json!(jane.id));
    assert_eq!(draft["media"][0]["assetId"], json!(photo));
    assert_eq!(draft["media"][0]["name"], "team.png");
    assert_eq!(draft["media"][0]["kind"], "image");
    assert_eq!(draft["media"][0]["ready"], true);
    assert_eq!(draft["posts"].as_array().unwrap().len(), 2);
    // The stand-in numbers groups and media across every test running beside this one, so its
    // ids are read from what it answered, not assumed ("g1", "m2").
    let medium = text(&draft["media"][0]["id"]);
    let asked: Vec<String> = test
        .api
        .publora
        .sent_with(key)
        .iter()
        .map(|sent| format!("{} {}", sent.method, sent.path))
        .collect();
    assert_eq!(
        asked[..4],
        [
            "POST create-post".to_string(),
            "POST get-upload-url".to_string(),
            format!("POST complete-media/{medium}"),
            format!("GET get-post/{id}")
        ]
    );
    let put: Vec<usize> = test
        .api
        .publora
        .sent_with("")
        .iter()
        .filter(|sent| sent.path == format!("/upload/{medium}"))
        .map(|sent| sent.bytes)
        .collect();
    assert_eq!(put, [3], "the photo's bytes, from R2");

    // Changed: its words, channels and first comment in Publora, a PDF in and out.
    let changed = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Hiring is a team sport, and…", "channels": ["linkedin-jane"],
                "firstComment": "", "tagIds": [] }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["content"], "Hiring is a team sport, and…");
    assert_eq!(changed.body["channels"], json!(["linkedin-jane"]));
    assert_eq!(changed.body["firstComment"], Value::Null);
    assert_eq!(changed.body["tags"], json!([]));
    assert_eq!(changed.body["refIds"], json!([quote]), "left out, kept");
    let with_deck = test.by(&jane).post(
        &format!("{publications}/{id}/media"),
        json!({ "assetId": deck }),
    );
    assert_eq!(with_deck.status, StatusCode::OK, "{with_deck:?}");
    let media = with_deck.body["media"].as_array().unwrap();
    assert_eq!(media.len(), 2);
    assert_eq!(media[1]["kind"], "document");
    let pdf = text(&media[1]["id"]);
    let without = test
        .by(&jane)
        .delete(&format!("{publications}/{id}/media/{pdf}"));
    assert_eq!(without.status, StatusCode::OK, "{without:?}");
    assert_eq!(without.body["media"].as_array().unwrap().len(), 1);

    // Listed, the latest first, with its idea and tags from here.
    let listed = test.by(&jane).get(&publications);
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(listed.body["publications"][0]["id"], json!(id));
    assert_eq!(listed.body["publications"][0]["media"], 1);
    assert_eq!(listed.body["next"], Value::Null);
    let drafts = test.by(&jane).get(&format!("{publications}?status=draft"));
    assert_eq!(drafts.body["publications"].as_array().unwrap().len(), 1);
    let none = test
        .by(&jane)
        .get(&format!("{publications}?status=published"));
    assert_eq!(none.body["publications"], json!([]));

    // Once out, it is as it is.
    test.api.publora.publish(key, &id);
    let late = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Too late" }),
    );
    assert_eq!(late.status, StatusCode::BAD_REQUEST, "{late:?}");
    assert!(
        text(&late.body["error"]).contains("can't be changed"),
        "{late:?}"
    );

    // Deleted there and forgotten here.
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&format!("{publications}/{id}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// What can't be drafted drafts nothing: no text, no channel, a channel on a platform we don't
/// publish to, one given twice, an idea, ref, tag or file not the org's, a file Publora takes none
/// of. Without the org's Publora key, there is nowhere to draft; outside the org, nothing.
fn refuses_what_cant_be_drafted(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let publications = format!("/v1/orgs/{org}/publications");
    let draft = |extra: Value| {
        let mut body = json!({ "content": "Hi", "channels": ["linkedin-jane"] });
        if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
            body.extend(extra.clone());
        }
        body
    };

    let keyless = test.by(&jane).post(&publications, draft(json!({})));
    assert_eq!(keyless.status, StatusCode::CONFLICT, "{keyless:?}");

    let key = "key-refusals";
    save_key(&test.by(&jane), &org, key);
    let notes = upload(&test.by(&jane), &org, "notes.txt", "text/plain");
    for refused in [
        draft(json!({ "content": "   " })),
        draft(json!({ "channels": [] })),
        draft(json!({ "channels": ["myspace-jane"] })),
        draft(json!({ "channels": ["linkedin-jane", "linkedin-jane"] })),
        draft(json!({ "ideaId": "missing" })),
        draft(json!({ "refIds": ["missing"] })),
        draft(json!({ "tagIds": ["missing"] })),
        draft(json!({ "assetIds": ["missing"] })),
        draft(json!({ "assetIds": [notes] })),
        draft(json!({ "scheduledTime": "2026-03-01T14:00:00.000Z" })),
    ] {
        let answer = test.by(&jane).post(&publications, refused.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    assert!(
        test.api.publora.sent_with(key).is_empty(),
        "nothing reached Publora"
    );
    assert_eq!(
        test.by(&lina).get(&publications).status,
        StatusCode::NOT_FOUND
    );
}

/// With the pretend Publora on, drafts are kept by the API as Publora would keep them: drafted,
/// read, changed, given a file, listed and deleted, nothing sent anywhere.
fn keeps_the_pretend_publoras_drafts(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let on = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(on.status, StatusCode::OK, "{on:?}");
    let publications = format!("/v1/orgs/{org}/publications");
    let photo = upload(&test.by(&jane), &org, "team.png", "image/png");

    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring", "channels": ["linkedin-mock-jane"], "assetIds": [photo] }),
    );
    assert_eq!(drafted.status, StatusCode::OK, "{drafted:?}");
    let id = text(&drafted.body["id"]);
    assert_eq!(drafted.body["status"], "draft");
    assert_eq!(drafted.body["media"][0]["assetId"], json!(photo));

    let changed = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Hiring, again", "firstComment": "More: https://acme.com" }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["content"], "Hiring, again");
    assert_eq!(changed.body["firstComment"], "More: https://acme.com");
    let medium = text(&changed.body["media"][0]["id"]);
    let without = test
        .by(&jane)
        .delete(&format!("{publications}/{id}/media/{medium}"));
    assert_eq!(without.body["media"], json!([]), "{without:?}");

    let listed = test.by(&jane).get(&publications);
    assert_eq!(
        listed.body["publications"][0]["id"],
        json!(id),
        "{listed:?}"
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{publications}/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&publications).body["publications"],
        json!([])
    );
}

/// Now, in milliseconds since 1970, as the API's clock reads it (the same machine's).
fn now() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970");
    i64::try_from(since.as_millis()).expect("now fits in an i64")
}

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// A member schedules a draft for a time ahead (not one past, nor under a minute ahead), Publora
/// told its time; reschedules it; takes it back to a draft, twice over. One breaking X's limit
/// can't go out, saying why; once fixed, it goes out now, and then can't be sent again.
fn schedules_publishes_and_unschedules_a_publication(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let key = "key-sending";
    save_key(&test.by(&jane), &org, key);
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring is a team sport.", "channels": ["linkedin-jane"] }),
    );
    let id = text(&drafted.body["id"]);
    let schedule = format!("{publications}/{id}/schedule");

    // A time past, or too soon, is refused, nothing sent.
    let past = test
        .by(&jane)
        .post(&schedule, json!({ "at": now() - 5 * MINUTE }));
    assert_eq!(past.status, StatusCode::BAD_REQUEST, "{past:?}");
    assert_eq!(past.body["error"], "That time has passed: pick one ahead.");
    let soon = test
        .by(&jane)
        .post(&schedule, json!({ "at": now() + 30_000 }));
    assert_eq!(soon.status, StatusCode::BAD_REQUEST, "{soon:?}");

    // Scheduled two days ahead: Publora told the status and the time, in its words.
    let at = now() + 2 * DAY;
    let scheduled = test.by(&jane).post(&schedule, json!({ "at": at }));
    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    assert_eq!(scheduled.body["status"], "scheduled");
    assert_eq!(scheduled.body["scheduledAt"], json!(at));
    let sent = test.api.publora.sent_with(key);
    let told = sent
        .iter()
        .rfind(|each| each.path == format!("update-post/{id}"))
        .expect("the schedule was sent");
    assert_eq!(told.body["status"], "scheduled");
    assert!(
        told.body["scheduledTime"]
            .as_str()
            .is_some_and(|time| time.ends_with('Z'))
    );

    // Rescheduled an hour later; then back to a draft, which a draft stays.
    let later = test
        .by(&jane)
        .post(&schedule, json!({ "at": at + 60 * MINUTE }));
    assert_eq!(
        later.body["scheduledAt"],
        json!(at + 60 * MINUTE),
        "{later:?}"
    );
    for _ in 0..2 {
        let back = test
            .by(&jane)
            .post(&format!("{publications}/{id}/unschedule"), json!({}));
        assert_eq!(back.status, StatusCode::OK, "{back:?}");
        assert_eq!(back.body["status"], "draft");
    }

    // Too long for X, it can't go out, saying why; fixed, it goes out now.
    let long = test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "x".repeat(312), "channels": ["linkedin-jane", "twitter-jane"] }),
    );
    assert_eq!(long.status, StatusCode::OK, "{long:?}");
    let publish = format!("{publications}/{id}/publish");
    let refused = test.by(&jane).post(&publish, json!({}));
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{refused:?}");
    assert_eq!(
        refused.body["error"],
        "It can't go out yet: X takes 280 characters; this is 312."
    );
    test.by(&jane).put(
        &format!("{publications}/{id}"),
        json!({ "content": "Hiring is a team sport." }),
    );
    let published = test.by(&jane).post(&publish, json!({}));
    assert_eq!(published.status, StatusCode::OK, "{published:?}");
    assert_eq!(published.body["status"], "published");
    let again = test.by(&jane).post(&schedule, json!({ "at": at }));
    assert_eq!(again.status, StatusCode::BAD_REQUEST, "{again:?}");
    let undone = test
        .by(&jane)
        .post(&format!("{publications}/{id}/unschedule"), json!({}));
    assert_eq!(undone.status, StatusCode::BAD_REQUEST, "{undone:?}");

    // None of that id, and no one outside the org.
    let none = test
        .by(&jane)
        .post(&format!("{publications}/nope/publish"), json!({}));
    assert_eq!(none.status, StatusCode::NOT_FOUND, "{none:?}");
    let lina = test.person("lina");
    assert_eq!(
        test.by(&lina).post(&publish, json!({})).status,
        StatusCode::NOT_FOUND
    );
}

/// With the pretend Publora on, a draft is scheduled, put back to a draft by a file going in (as
/// Publora demotes it), and published now, nothing sent anywhere.
fn sends_on_the_pretend_publora(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let on = test.by(&jane).put(
        &format!("/v1/orgs/{org}/settings"),
        json!({ "mockPublora": true }),
    );
    assert_eq!(on.status, StatusCode::OK, "{on:?}");
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring", "channels": ["linkedin-mock-jane"] }),
    );
    let id = text(&drafted.body["id"]);

    let at = now() + DAY;
    let scheduled = test.by(&jane).post(
        &format!("{publications}/{id}/schedule"),
        json!({ "at": at }),
    );
    assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
    assert_eq!(scheduled.body["status"], "scheduled");
    assert_eq!(scheduled.body["scheduledAt"], json!(at));

    let photo = upload(&test.by(&jane), &org, "team.png", "image/png");
    let demoted = test.by(&jane).post(
        &format!("{publications}/{id}/media"),
        json!({ "assetId": photo }),
    );
    assert_eq!(demoted.body["status"], "draft", "{demoted:?}");

    let published = test
        .by(&jane)
        .post(&format!("{publications}/{id}/publish"), json!({}));
    assert_eq!(published.status, StatusCode::OK, "{published:?}");
    assert_eq!(published.body["status"], "published");
    let listed = test
        .by(&jane)
        .get(&format!("{publications}?status=published"));
    assert_eq!(
        listed.body["publications"][0]["id"],
        json!(id),
        "{listed:?}"
    );
}

/// What is scheduled lists in the order it goes out, whatever order it was drafted in; a span
/// (a calendar's days) keeps to what goes out within it, and a span half given, backwards or
/// too long is refused.
fn lists_what_is_scheduled_soonest_first(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    save_key(&test.by(&jane), &org, "key-soonest");
    let publications = format!("/v1/orgs/{org}/publications");
    let draft = |content: &str, at: i64| {
        let drafted = test.by(&jane).post(
            &publications,
            json!({ "content": content, "channels": ["linkedin-jane"] }),
        );
        let id = text(&drafted.body["id"]);
        let scheduled = test.by(&jane).post(
            &format!("{publications}/{id}/schedule"),
            json!({ "at": at }),
        );
        assert_eq!(scheduled.status, StatusCode::OK, "{scheduled:?}");
        id
    };
    let later = draft("Friday's", now() + 3 * DAY);
    let sooner = draft("Tuesday's", now() + DAY);

    let ids = |path: &str| {
        let listed = test.by(&jane).get(path);
        assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
        listed.body["publications"]
            .as_array()
            .unwrap()
            .iter()
            .map(|each| text(&each["id"]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&format!("{publications}?status=scheduled")),
        [sooner.clone(), later.clone()]
    );

    // A calendar's two days keep to what goes out within them.
    let start = now();
    assert_eq!(
        ids(&format!(
            "{publications}?status=scheduled&after={start}&before={}",
            start + 2 * DAY
        )),
        [sooner]
    );

    // One end without the other, a span backwards, or one over 62 days: refused.
    for asked in [
        format!("after={start}"),
        format!("after={}&before={start}", start + DAY),
        format!("after={start}&before={}", start + 63 * DAY),
    ] {
        let refused = test.by(&jane).get(&format!("{publications}?{asked}"));
        assert_eq!(
            refused.status,
            StatusCode::BAD_REQUEST,
            "{asked}: {refused:?}"
        );
    }
}

fn main() {
    support::people::run(
        19,
        &tests![
            drafts_changes_and_deletes_a_publication,
            refuses_what_cant_be_drafted,
            keeps_the_pretend_publoras_drafts,
            schedules_publishes_and_unschedules_a_publication,
            sends_on_the_pretend_publora,
            lists_what_is_scheduled_soonest_first
        ],
    );
}
