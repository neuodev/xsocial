//! The ideas, their groups and the content tags (src/content/), over HTTP on the real build
//! (packages/testing): the board an org starts with, ideas added on top and moved, linked to
//! the org's tags and refs, found by group, tag and words, a page at a time; and what each
//! refuses.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Person, Test, text};

/// Jane's org, Acme, with Omar a member of it.
fn acme(test: &Test) -> (Person, Person, String) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (jane, omar, org)
}

/// Adds the idea `body` to `org`, with `more` of its fields (`groupId`, `tagIds`, `refIds`); its id.
fn add_idea(by: &As<'_>, org: &str, body: &str, more: Value) -> String {
    let mut idea = json!({ "body": body });
    if let (Some(idea), Some(more)) = (idea.as_object_mut(), more.as_object()) {
        idea.extend(more.clone());
    }
    let added = by.post(&format!("/v1/orgs/{org}/ideas"), idea);
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    text(&added.body["id"])
}

/// The bodies of a page of ideas, in its order.
fn bodies(page: &Value) -> Vec<String> {
    page["ideas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|idea| text(&idea["body"]))
        .collect()
}

/// The board's groups, as (name, how many ideas), left to right, and their ids.
fn board(by: &As<'_>, org: &str) -> (Vec<(String, i64)>, Vec<String>) {
    let groups = by.get(&format!("/v1/orgs/{org}/idea-groups"));
    assert_eq!(groups.status, StatusCode::OK, "{groups:?}");
    let groups = groups.body["groups"].as_array().unwrap().clone();
    let shown = groups
        .iter()
        .map(|group| (text(&group["name"]), group["ideas"].as_i64().unwrap()))
        .collect();
    let ids = groups.iter().map(|group| text(&group["id"])).collect();
    (shown, ids)
}

fn named(names: &[(&str, i64)]) -> Vec<(String, i64)> {
    names
        .iter()
        .map(|(name, ideas)| (name.to_string(), *ideas))
        .collect()
}

/// An org's board starts with New, Drafting and Ready. An idea with no group goes on top of New;
/// any member sees the org's ideas, and someone outside the org none.
fn starts_a_board_and_adds_ideas_on_top(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");

    let (groups, _) = board(&test.by(&omar), &org);
    assert_eq!(groups, named(&[("New", 0), ("Drafting", 0), ("Ready", 0)]));

    add_idea(&test.by(&jane), &org, " Why we hire slowly ", json!({}));
    let second = test.by(&omar).post(
        &format!("/v1/orgs/{org}/ideas"),
        json!({ "body": "Our first 100 customers" }),
    );
    assert_eq!(second.status, StatusCode::CREATED, "{second:?}");
    assert_eq!(second.body["createdBy"], json!(omar.id));
    assert_eq!(second.body["tags"], json!([]));

    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/ideas"));
    assert_eq!(
        bodies(&listed.body),
        ["Our first 100 customers", "Why we hire slowly"]
    );
    let (groups, _) = board(&test.by(&jane), &org);
    assert_eq!(groups, named(&[("New", 2), ("Drafting", 0), ("Ready", 0)]));

    let ideas = format!("/v1/orgs/{org}/ideas");
    assert_eq!(test.by(&lina).get(&ideas).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/idea-groups"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// An idea takes the org's content tags and refs, each once, and is found by them; a tag
/// renamed shows renamed, and removed, leaves the idea.
fn tags_ideas_and_links_them_to_refs(test: &Test) {
    let (jane, omar, org) = acme(test);
    let tags = format!("/v1/orgs/{org}/content-tags");
    let hiring = test.by(&jane).post(&tags, json!({ "name": " Hiring " }));
    assert_eq!(hiring.status, StatusCode::CREATED, "{hiring:?}");
    assert_eq!(hiring.body["name"], "Hiring");
    let hiring = text(&hiring.body["id"]);
    assert_eq!(
        test.by(&omar)
            .post(&tags, json!({ "name": "hiring" }))
            .status,
        StatusCode::CONFLICT
    );
    let founders = text(
        &test
            .by(&omar)
            .post(&tags, json!({ "name": "Founders" }))
            .body["id"],
    );
    let saved = test.by(&jane).post(
        &format!("/v1/orgs/{org}/refs"),
        json!({ "urn": "urn:li:activity:1", "url": "https://www.linkedin.com/feed/update/1/",
                "author": { "name": null, "url": null, "pictureUrl": null, "headline": null },
                "context": null, "text": "How we hire", "media": [],
                "counts": { "reactions": null, "comments": null, "reposts": null },
                "posted": null, "pageUrl": "https://www.linkedin.com/feed/" }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    let saved = text(&saved.body["id"]);

    let id = add_idea(
        &test.by(&jane),
        &org,
        "Why we hire slowly",
        json!({ "tagIds": [hiring, founders], "refIds": [saved] }),
    );
    add_idea(
        &test.by(&jane),
        &org,
        "Our pricing",
        json!({ "tagIds": [founders] }),
    );
    let idea = test.by(&omar).get(&format!("/v1/orgs/{org}/ideas/{id}"));
    let names: Vec<String> = idea.body["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| text(&tag["name"]))
        .collect();
    assert_eq!(names, ["Founders", "Hiring"]);
    assert_eq!(idea.body["refIds"], json!([saved]));

    let by_tag = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/ideas?tag={hiring}"));
    assert_eq!(bodies(&by_tag.body), ["Why we hire slowly"]);
    let by_words = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/ideas?search=HIRE%20why"));
    assert_eq!(bodies(&by_words.body), ["Why we hire slowly"]);

    let renamed = test
        .by(&omar)
        .put(&format!("{tags}/{hiring}"), json!({ "name": "Hiring now" }));
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    assert_eq!(
        test.by(&omar)
            .put(&format!("{tags}/{hiring}"), json!({ "name": "founders" }))
            .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        test.by(&jane).delete(&format!("{tags}/{founders}")).status,
        StatusCode::NO_CONTENT
    );
    let idea = test.by(&jane).get(&format!("/v1/orgs/{org}/ideas/{id}"));
    assert_eq!(idea.body["tags"][0]["name"], "Hiring now");
    assert_eq!(idea.body["tags"].as_array().unwrap().len(), 1);

    let cleared = test.by(&omar).put(
        &format!("/v1/orgs/{org}/ideas/{id}"),
        json!({ "body": "Why we hire slowly, and why it works", "refIds": [] }),
    );
    assert_eq!(cleared.status, StatusCode::OK, "{cleared:?}");
    assert_eq!(cleared.body["refIds"], json!([]));
    assert_eq!(cleared.body["tags"].as_array().unwrap().len(), 1, "kept");
}

/// Ideas move between groups and within one; groups are added, renamed, ordered and removed,
/// a removed group's ideas going to the bottom of the first group left, and the last one stays.
fn moves_ideas_and_orders_the_board(test: &Test) {
    let (jane, omar, org) = acme(test);
    let (_, ids) = board(&test.by(&jane), &org);
    let (new, drafting, ready) = (ids[0].clone(), ids[1].clone(), ids[2].clone());
    let a = add_idea(&test.by(&jane), &org, "a", json!({}));
    let b = add_idea(&test.by(&jane), &org, "b", json!({ "groupId": drafting }));
    let c = add_idea(&test.by(&jane), &org, "c", json!({ "groupId": drafting }));
    let place = |idea: &str, group: &str, index: usize| {
        test.by(&omar).put(
            &format!("/v1/orgs/{org}/ideas/{idea}/place"),
            json!({ "groupId": group, "index": index }),
        )
    };
    let in_group = |group: &str| {
        bodies(
            &test
                .by(&jane)
                .get(&format!("/v1/orgs/{org}/ideas?group={group}"))
                .body,
        )
    };

    assert_eq!(in_group(&drafting), ["c", "b"]);
    assert_eq!(place(&a, &drafting, 1).status, StatusCode::OK);
    assert_eq!(in_group(&drafting), ["c", "a", "b"]);
    assert_eq!(place(&c, &drafting, 9).status, StatusCode::OK);
    assert_eq!(in_group(&drafting), ["a", "b", "c"]);
    assert_eq!(in_group(&new), Vec::<String>::new());

    let groups = format!("/v1/orgs/{org}/idea-groups");
    let published = test.by(&omar).post(&groups, json!({ "name": "Published" }));
    assert_eq!(published.status, StatusCode::CREATED, "{published:?}");
    let published = text(&published.body["id"]);
    assert_eq!(
        test.by(&omar)
            .post(&groups, json!({ "name": "ready" }))
            .status,
        StatusCode::CONFLICT
    );
    let renamed = test
        .by(&omar)
        .put(&format!("{groups}/{new}"), json!({ "name": "Inbox" }));
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    let ordered = test.by(&omar).put(
        &format!("{groups}/order"),
        json!({ "ids": [ready, drafting, new, published] }),
    );
    assert_eq!(ordered.status, StatusCode::OK, "{ordered:?}");
    assert_eq!(
        test.by(&omar)
            .put(
                &format!("{groups}/order"),
                json!({ "ids": [ready, drafting] })
            )
            .status,
        StatusCode::BAD_REQUEST
    );

    // Ready, now first, is where Drafting's ideas go.
    let d = add_idea(&test.by(&jane), &org, "d", json!({ "groupId": ready }));
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{groups}/{drafting}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(in_group(&ready), ["d", "a", "b", "c"]);
    let (shown, _) = board(&test.by(&jane), &org);
    assert_eq!(
        shown,
        named(&[("Ready", 4), ("Inbox", 0), ("Published", 0)])
    );
    assert!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/ideas/{d}"))
            .status
            .is_success()
    );

    for group in [&new, &published] {
        assert_eq!(
            test.by(&jane).delete(&format!("{groups}/{group}")).status,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(
        test.by(&jane).delete(&format!("{groups}/{ready}")).status,
        StatusCode::CONFLICT,
        "the last group stays"
    );
    assert_eq!(
        test.by(&jane).delete(&format!("{groups}/{ready}x")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        place(&b, "no-such-group", 0).status,
        StatusCode::BAD_REQUEST
    );
}

/// The ideas come a page at a time, in the board's order, each page saying where the next one
/// starts, none after the last.
fn pages_through_the_ideas(test: &Test) {
    let (jane, _, org) = acme(test);
    for body in ["c", "b", "a"] {
        add_idea(&test.by(&jane), &org, body, json!({}));
    }

    let first = test.by(&jane).get(&format!("/v1/orgs/{org}/ideas?limit=2"));
    assert_eq!(bodies(&first.body), ["a", "b"]);
    let next = text(&first.body["next"]);
    let second = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/ideas?limit=2&from={next}"));
    assert_eq!(bodies(&second.body), ["c"]);
    assert_eq!(second.body["next"], Value::Null);
}

/// What can't be an idea, a tag or a group is refused, saying why; an idea or tag that isn't
/// there is a 404.
fn refuses_what_is_not_an_idea(test: &Test) {
    let (jane, _, org) = acme(test);
    let ideas = format!("/v1/orgs/{org}/ideas");
    let refused = |body: Value| test.by(&jane).post(&ideas, body).status;
    let tag = text(
        &test
            .by(&jane)
            .post(
                &format!("/v1/orgs/{org}/content-tags"),
                json!({ "name": "Hiring" }),
            )
            .body["id"],
    );

    assert_eq!(refused(json!({ "body": "  " })), StatusCode::BAD_REQUEST);
    assert_eq!(
        refused(json!({ "body": "x".repeat(20_001) })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "body": "a", "tagIds": [tag, tag] })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "body": "a", "tagIds": ["no-such-tag"] })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "body": "a", "refIds": ["no-such-ref"] })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "body": "a", "groupId": "no-such-group" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "body": "a", "title": "x" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&jane)
            .post(
                &format!("/v1/orgs/{org}/content-tags"),
                json!({ "name": "x".repeat(41) })
            )
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&jane).get(&format!("{ideas}/no-such-idea")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .put(&format!("{ideas}/no-such-idea"), json!({ "body": "a" }))
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{ideas}/no-such-idea"))
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/content-tags/no-such-tag"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// Members comment on an idea in threads, as on an issue: a comment opens a thread, replies follow
/// it one level deep, each with its replies on a page of threads, oldest first; only a comment's
/// writer edits it, its writer or an admin removes it, an opener taking its replies; someone
/// outside the org sees none, and the idea removed, its comments go.
fn comments_on_an_idea(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");
    let idea = add_idea(&test.by(&jane), &org, "Why we hire slowly", json!({}));
    let other = add_idea(&test.by(&jane), &org, "Our first customers", json!({}));
    let thread = format!("/v1/orgs/{org}/ideas/{idea}/comments");
    let write = |by: &Person, path: &str, body: Value| test.by(by).post(path, body);

    let opener = write(&jane, &thread, json!({ "body": " Lead with the number. " }));
    assert_eq!(opener.status, StatusCode::CREATED, "{opener:?}");
    assert_eq!(opener.body["body"], "Lead with the number.");
    assert_eq!(opener.body["ideaId"], json!(idea));
    let opener_id = text(&opener.body["id"]);
    let reply = write(
        &omar,
        &thread,
        json!({ "body": "Agreed.", "replyTo": opener_id }),
    );
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    assert_eq!(reply.body["parentId"], json!(opener_id));
    write(&omar, &thread, json!({ "body": "A thread of its own." }));
    assert_eq!(
        write(&omar, &thread, json!({ "body": "  " })).status,
        StatusCode::BAD_REQUEST
    );

    // A page holds threads, each with its replies.
    let page = test.by(&omar).get(&thread);
    let threads = page.body["comments"].as_array().unwrap();
    assert_eq!(threads.len(), 2, "{page:?}");
    assert_eq!(threads[0]["replies"][0]["body"], "Agreed.");
    assert_eq!(threads[1]["replies"], json!([]));

    // One level deep, on its own idea, to a comment there is.
    let reply_id = text(&reply.body["id"]);
    let deeper = write(&jane, &thread, json!({ "body": "x", "replyTo": reply_id }));
    assert_eq!(deeper.status, StatusCode::BAD_REQUEST, "{deeper:?}");
    let elsewhere = format!("/v1/orgs/{org}/ideas/{other}/comments");
    let across = write(
        &jane,
        &elsewhere,
        json!({ "body": "x", "replyTo": opener_id }),
    );
    assert_eq!(across.status, StatusCode::BAD_REQUEST, "{across:?}");
    let nowhere = write(&jane, &thread, json!({ "body": "x", "replyTo": "nothing" }));
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);

    // Only its writer edits it; its writer or an admin removes it.
    let opener_path = format!("/v1/orgs/{org}/idea-comments/{opener_id}");
    let reply_path = format!("/v1/orgs/{org}/idea-comments/{reply_id}");
    assert_eq!(
        test.by(&omar)
            .put(&opener_path, json!({ "body": "Mine now" }))
            .status,
        StatusCode::FORBIDDEN
    );
    let edited = test.by(&jane).put(
        &opener_path,
        json!({ "body": "Lead with the number, then why." }),
    );
    assert_eq!(edited.status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited.body["body"], "Lead with the number, then why.");
    assert_eq!(
        test.by(&omar).delete(&opener_path).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(test.by(&lina).get(&thread).status, StatusCode::NOT_FOUND);

    // The opener removed, its replies go with it; the idea removed, the rest.
    assert_eq!(
        test.by(&jane).delete(&opener_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&omar).delete(&reply_path).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/ideas/{idea}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(test.by(&jane).get(&thread).status, StatusCode::NOT_FOUND);
}

fn main() {
    support::people::run(
        17,
        &tests![
            starts_a_board_and_adds_ideas_on_top,
            tags_ideas_and_links_them_to_refs,
            moves_ideas_and_orders_the_board,
            pages_through_the_ideas,
            refuses_what_is_not_an_idea,
            comments_on_an_idea,
        ],
    );
}
