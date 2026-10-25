//! The ref routes (src/refs.rs), called over HTTP on the real build (packages/testing): the posts
//! the org's members save as references, saved again as pages show them, noted and removed.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Test, text};

/// A post as Recruitera's posts page shows it, `urn` its URN.
fn post(urn: &str) -> Value {
    json!({
        "urn": urn,
        "url": format!("https://www.linkedin.com/feed/update/{urn}/"),
        "author": { "name": " Recruitera\n", "url": "https://www.linkedin.com/company/recruitera-ai/posts",
                    "pictureUrl": null, "headline": "5,818 followers" },
        "context": "  ",
        "text": "So, have you checked us out yet?",
        "media": [{ "kind": "image", "url": "https://media.licdn.com/i", "alt": null }],
        "counts": { "reactions": 6, "comments": null, "reposts": 1 },
        "posted": { "at": 1_792_071_206_994_i64, "precision": 86_400_000 },
        "pageUrl": "https://www.linkedin.com/company/recruitera-ai/posts/",
    })
}

/// A member saves a post as a ref; saved again as a page shows it later, it is brought up to
/// date, keeping what the page no longer shows; another member notes it, and
/// removes it.
fn saves_notes_and_removes_a_ref(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    const FIRST: &str = "urn:li:activity:7517177661505503232";
    const SECOND: &str = "urn:li:ugcPost:7515394705287716864";

    let saved = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/refs"), post(FIRST));
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["author"]["name"], "Recruitera");
    assert_eq!(saved.body["context"], Value::Null);
    assert_eq!(saved.body["savedBy"], json!(jane.id));
    let id = text(&saved.body["id"]);

    // Omar's page shows it later: more reactions, no media drawn yet.
    let mut later = post(FIRST);
    later["counts"] = json!({ "reactions": 9, "comments": 2, "reposts": null });
    later["media"] = json!([]);
    let again = test.by(&omar).post(&format!("/v1/orgs/{org}/refs"), later);
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["id"], json!(id));
    assert_eq!(
        again.body["counts"],
        json!({ "reactions": 9, "comments": 2, "reposts": 1 })
    );
    assert_eq!(again.body["media"].as_array().unwrap().len(), 1);
    assert_eq!(again.body["savedBy"], json!(jane.id));
    assert_eq!(
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/refs"), post(SECOND))
            .status,
        StatusCode::OK
    );

    // Found by its URN, to know it is saved already; a copy that isn't the org's file is refused.
    let found = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/refs?urn={FIRST}"))
        .body;
    assert_eq!(found["refs"].as_array().map(Vec::len), Some(1));
    assert_eq!(found["refs"][0]["id"], json!(id));
    let mut copied = post(FIRST);
    copied["media"] = json!([{ "kind": "image", "url": "https://media.licdn.com/a",
                               "alt": null, "assetId": "not-ours" }]);
    let refused = test.by(&jane).post(&format!("/v1/orgs/{org}/refs"), copied);
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);

    let note = |note: Value| {
        test.by(&omar).put(
            &format!("/v1/orgs/{org}/refs/{id}/note"),
            json!({ "note": note }),
        )
    };
    assert_eq!(
        note(json!(" Open with a question. ")).body["note"],
        "Open with a question."
    );
    assert_eq!(note(json!("  ")).body["note"], Value::Null);
    assert_eq!(
        note(json!("a".repeat(20_000))).status,
        StatusCode::OK,
        "a few pages"
    );
    assert_eq!(
        note(json!("a".repeat(20_001))).status,
        StatusCode::BAD_REQUEST
    );

    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/refs"));
    assert_eq!(listed.body["refs"].as_array().unwrap().len(), 2);
    let path = format!("/v1/orgs/{org}/refs/{id}");
    assert_eq!(test.by(&omar).delete(&path).status, StatusCode::NO_CONTENT);
    assert_eq!(test.by(&omar).delete(&path).status, StatusCode::NOT_FOUND);
}

/// A URN that is no post's, or a time with no precision, saves nothing. Outside the org, its
/// refs don't exist.
fn refuses_what_is_no_post(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let mut unrounded = post("urn:li:activity:1");
    unrounded["posted"]["precision"] = json!(0);

    for refused in [
        post("urn:li:inAppPromotion:16342"),
        post("7517177661505503232"),
        unrounded,
    ] {
        let answer = test
            .by(&jane)
            .post(&format!("/v1/orgs/{org}/refs"), refused);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{answer:?}");
    }
    assert!(
        test.by(&jane).get(&format!("/v1/orgs/{org}/refs")).body["refs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        test.by(&lina).get(&format!("/v1/orgs/{org}/refs")).status,
        StatusCode::NOT_FOUND
    );
}

/// LinkedIn's link to the post of number `id`.
fn linkedin(id: u64) -> String {
    format!("https://www.linkedin.com/feed/update/urn:li:activity:{id}")
}

/// Jane, her org, and a lead of hers collected: a post of the lead's on hiring (101), a comment
/// on Bob's post on remote work (102, on post 9), and a reaction to Ann's post (103, on post 8).
/// Her, the org, and the activities' ids, in that order.
fn collected(test: &Test) -> (support::people::Person, String, [String; 3]) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let raw = json!({ "id": "x" });
    test.by(&jane).scraped_items(
        &org,
        &lead,
        vec![
            json!({ "kind": "post", "externalId": "101", "url": linkedin(101),
                    "text": "Why we hire slowly", "occurredAt": 1_791_000_000_000_i64,
                    "engagement": { "reactions": 9, "comments": 2, "shares": 1,
                                    "kinds": [{ "reaction": "like", "count": 9 }] },
                    "raw": raw }),
            json!({ "kind": "comment", "externalId": "102", "url": linkedin(102),
                    "text": "Great point", "occurredAt": 1_791_000_060_000_i64,
                    "target": { "url": linkedin(9), "text": "Remote work is here", "author": "Bob" },
                    "raw": raw }),
            json!({ "kind": "reaction", "externalId": "103", "url": linkedin(103),
                    "target": { "url": linkedin(8), "text": "Ship weekly", "author": "Ann" },
                    "raw": raw }),
        ],
    );
    let feed = test.by(&jane).get(&format!("/v1/orgs/{org}/feed"));
    let id = |number: u64| {
        feed.body["activities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|activity| activity["url"] == json!(linkedin(number)))
            .map(|activity| text(&activity["id"]))
            .unwrap_or_else(|| panic!("{number} in the feed"))
    };
    let ids = [id(101), id(102), id(103)];
    (jane, org, ids)
}

/// What a list of refs holds of each: its kind, and its URN or its words.
fn shown(refs: &Value) -> Vec<String> {
    refs.as_array()
        .unwrap()
        .iter()
        .map(|saved| {
            let what = saved["urn"]
                .as_str()
                .or(saved["text"].as_str())
                .unwrap_or("");
            format!("{} {what}", text(&saved["kind"]))
        })
        .collect()
}

/// A member saves at once a lead's post, comment and reaction (each as the post it is or was
/// on), a link with its page, and a text, all tagged; saved again, an activity's ref is brought
/// up to date, keeping its tags. The refs are listed by kind, tag and words, a page at a time;
/// a link's page reads back, and goes with it.
fn saves_activities_links_and_texts_at_once(test: &Test) {
    let (jane, org, [post, comment, reaction]) = collected(test);
    let hiring = test.by(&jane).post(
        &format!("/v1/orgs/{org}/content-tags"),
        json!({ "name": "Hiring" }),
    );
    let hiring = text(&hiring.body["id"]);
    let refs = format!("/v1/orgs/{org}/refs");

    let added = test.by(&jane).post(
        &format!("{refs}/add"),
        json!({
            "activities": [{ "id": post }, { "id": comment }, { "id": reaction, "note": " Ann's cadence " }],
            "links": [{ "url": "https://acme.com/hiring", "title": " Hiring at Acme ",
                        "page": "Hiring at Acme\n\nWe hire slowly." }],
            "texts": [{ "text": " Hire slowly, fire fast. " }],
            "tagIds": [hiring],
        }),
    );
    assert_eq!(added.status, StatusCode::OK, "{added:?}");
    assert_eq!(
        shown(&added.body["refs"]),
        [
            "linkedin-post urn:li:activity:101",
            "linkedin-post urn:li:activity:9",
            "linkedin-post urn:li:activity:8",
            "link ",
            "text Hire slowly, fire fast.",
        ]
    );
    let saved = added.body["refs"].as_array().unwrap();
    let [lead_post, on_bobs, on_anns, link, quote] = [0, 1, 2, 3, 4].map(|index| &saved[index]);
    assert_eq!(lead_post["text"], "Why we hire slowly");
    assert_eq!(lead_post["counts"]["reactions"], 9);
    assert_eq!(lead_post["activityId"], json!(post));
    assert_eq!(on_bobs["author"]["name"], "Bob");
    assert_eq!(on_bobs["text"], "Remote work is here");
    assert_eq!(on_bobs["context"], "A lead commented on this");
    assert_eq!(on_bobs["note"], "A lead commented: Great point");
    assert_eq!(on_anns["note"], "Ann's cadence");
    assert_eq!(link["title"], "Hiring at Acme");
    assert_eq!(link["pageLength"], 31);
    assert_eq!(quote["url"], Value::Null);
    for saved in saved {
        assert_eq!(saved["tags"][0]["name"], "Hiring", "{saved}");
        assert_eq!(saved["savedBy"], json!(jane.id));
    }

    let link_id = text(&link["id"]);
    let page = test.by(&jane).get(&format!("{refs}/{link_id}/page"));
    assert_eq!(
        page.body,
        json!({ "text": "Hiring at Acme\n\nWe hire slowly." })
    );
    let post_id = text(&lead_post["id"]);
    assert_eq!(
        test.by(&jane).get(&format!("{refs}/{post_id}/page")).status,
        StatusCode::NOT_FOUND,
        "a post keeps no page"
    );

    // The comment saved again, noted: the same ref, its tags kept.
    let again = test.by(&jane).post(
        &format!("{refs}/add"),
        json!({ "activities": [{ "id": comment, "note": "Bob's hook" }] }),
    );
    assert_eq!(again.body["refs"][0]["id"], on_bobs["id"]);
    assert_eq!(again.body["refs"][0]["note"], "Bob's hook");
    assert_eq!(again.body["refs"][0]["tags"][0]["name"], "Hiring");

    let listed = |query: &str| {
        let answer = test.by(&jane).get(&format!("{refs}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{query}: {answer:?}");
        answer.body
    };
    assert_eq!(shown(&listed("?kind=link")["refs"]), ["link "]);
    let mut slow = shown(&listed("?search=Hire%20SLOWLY")["refs"]);
    slow.sort();
    assert_eq!(
        slow,
        [
            "linkedin-post urn:li:activity:101",
            "text Hire slowly, fire fast."
        ]
    );
    assert_eq!(
        shown(&listed("?search=bob%27s")["refs"]).len(),
        1,
        "by its note"
    );
    assert_eq!(
        listed(&format!("?tag={hiring}"))["refs"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    let first = listed("?limit=3");
    assert_eq!(first["refs"].as_array().unwrap().len(), 3);
    let next = text(&first["next"]);
    let rest = listed(&format!("?limit=3&from={next}"));
    assert_eq!(rest["refs"].as_array().unwrap().len(), 2);
    assert_eq!(rest["next"], Value::Null);

    let untagged = test
        .by(&jane)
        .put(&format!("{refs}/{link_id}/tags"), json!({ "tagIds": [] }));
    assert_eq!(untagged.body["tags"], json!([]));
    assert_eq!(
        listed(&format!("?tag={hiring}"))["refs"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        test.by(&jane).get(&format!("{refs}/{link_id}")).body["id"],
        json!(link_id)
    );

    assert_eq!(
        test.by(&jane).delete(&format!("{refs}/{link_id}")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&format!("{refs}/{link_id}/page")).status,
        StatusCode::NOT_FOUND
    );
}

/// What can't be saved saves nothing: an activity or tag not the org's, a link not to a web
/// page, a blank text, more than 50 at once. A kind no ref has is refused.
fn refuses_refs_that_cannot_be_saved(test: &Test) {
    let (jane, org, [post, ..]) = collected(test);
    let lina = test.person("lina");
    let other = test.by(&lina).org("Globex");
    let refs = format!("/v1/orgs/{org}/refs");
    let many: Vec<Value> = (0..51).map(|_| json!({ "text": "Again" })).collect();

    for refused in [
        json!({ "activities": [{ "id": post }, { "id": "missing" }] }),
        json!({ "links": [{ "url": "ftp://acme.com/a" }] }),
        json!({ "texts": [{ "text": "   " }] }),
        json!({ "texts": [{ "text": "Fine" }], "tagIds": ["missing"] }),
        json!({ "texts": many }),
        json!({ "urls": ["https://acme.com"] }),
    ] {
        let answer = test.by(&jane).post(&format!("{refs}/add"), refused.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    assert!(
        test.by(&jane).get(&refs).body["refs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        test.by(&jane).get(&format!("{refs}?kind=quote")).status,
        StatusCode::BAD_REQUEST
    );
    let theirs = test.by(&lina).post(
        &format!("/v1/orgs/{other}/refs/add"),
        json!({ "activities": [{ "id": post }] }),
    );
    assert_eq!(theirs.status, StatusCode::BAD_REQUEST, "Acme's activity");
}

/// A member drops a screenshot into the library and saves it as a file ref, with what it is, an
/// address and where it comes from; saved again, it is the same ref, brought up to date. A PDF
/// is a file ref too, its file named. They change what one says (taking the address off), find it
/// by its source, and remove it, leaving the file in the library. Another org's file, one that
/// isn't there, an address that isn't one, and a text's title are refused.
fn saves_files_and_changes_what_they_say(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let refs = format!("/v1/orgs/{org}/refs");
    let assets = format!("/v1/orgs/{org}/assets");
    let upload = |name: &str, mime: &str| {
        let answer = test.by(&jane).upload(
            &format!("{assets}?name={name}&purpose=reference"),
            mime,
            vec![1, 2, 3],
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    };
    let shot = upload("pricing.png", "image/png");
    let deck = upload("deck.pdf", "application/pdf");

    let saved = test.by(&jane).post(
        &format!("{refs}/add"),
        json!({ "files": [{ "assetId": shot, "title": " Stripe's pricing page ",
                             "url": "https://stripe.com/pricing", "note": "Three tiers" },
                           { "assetId": deck }] }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    let image = &saved.body["refs"][0];
    assert_eq!(image["kind"], "file");
    assert_eq!(image["assetId"], json!(shot));
    assert_eq!(
        image["file"],
        json!({ "name": "pricing.png", "kind": "image", "mime": "image/png", "bytes": 3 })
    );
    assert_eq!(image["title"], "Stripe's pricing page");
    assert_eq!(image["url"], "https://stripe.com/pricing");
    assert_eq!(image["source"], Value::Null);
    let pdf = &saved.body["refs"][1];
    assert_eq!(pdf["file"]["kind"], "file");
    assert_eq!(pdf["file"]["name"], "deck.pdf");
    let id = text(&image["id"]);

    let again = test.by(&jane).post(
        &format!("{refs}/add"),
        json!({ "files": [{ "assetId": shot, "source": "Stripe's blog" }] }),
    );
    let again = &again.body["refs"][0];
    assert_eq!(again["id"], json!(id), "one file is one ref");
    assert_eq!(
        (&again["title"], &again["source"], &again["note"]),
        (
            &json!("Stripe's pricing page"),
            &json!("Stripe's blog"),
            &json!("Three tiers")
        )
    );

    let changed = test.by(&jane).put(
        &format!("{refs}/{id}"),
        json!({ "title": "Stripe pricing", "url": "" }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["title"], "Stripe pricing");
    assert_eq!(changed.body["url"], Value::Null);
    assert_eq!(changed.body["source"], "Stripe's blog", "left out, kept");
    let found = test.by(&jane).get(&format!("{refs}?kind=file&search=blog"));
    let found: Vec<String> = found.body["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|saved| text(&saved["id"]))
        .collect();
    assert_eq!(found, std::slice::from_ref(&id), "found by its source");

    for refused in [
        json!({ "files": [{ "assetId": "missing" }] }),
        json!({ "files": [{ "assetId": shot, "url": "stripe.com" }] }),
        json!({ "images": [{ "assetId": shot }] }),
    ] {
        let answer = test.by(&jane).post(&format!("{refs}/add"), refused.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    assert_eq!(
        test.by(&jane)
            .put(&format!("{refs}/{id}"), json!({ "url": "stripe.com" }))
            .status,
        StatusCode::BAD_REQUEST
    );
    let text_ref = test.by(&jane).post(
        &format!("{refs}/add"),
        json!({ "texts": [{ "text": "Hire slowly" }] }),
    );
    let text_id = text(&text_ref.body["refs"][0]["id"]);
    assert_eq!(
        test.by(&jane)
            .put(&format!("{refs}/{text_id}"), json!({ "title": "A title" }))
            .status,
        StatusCode::NOT_FOUND,
        "only a file's are the user's to write"
    );
    let lina = test.person("lina");
    let other = test.by(&lina).org("Globex");
    let theirs = test.by(&lina).post(
        &format!("/v1/orgs/{other}/refs/add"),
        json!({ "files": [{ "assetId": shot }] }),
    );
    assert_eq!(theirs.status, StatusCode::BAD_REQUEST, "Acme's file");

    assert_eq!(
        test.by(&jane).delete(&format!("{refs}/{id}")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&format!("{assets}/{shot}")).status,
        StatusCode::OK,
        "the file stays in the library"
    );
}

/// The feed finds activities by their words: in what they say, the post they were on, and its
/// author; its counts too.
fn finds_activities_in_the_feed_by_their_words(test: &Test) {
    let (jane, org, [post, comment, _]) = collected(test);
    let found = |search: &str| -> Vec<String> {
        let answer = test
            .by(&jane)
            .get(&format!("/v1/orgs/{org}/feed?search={search}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["activities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|activity| text(&activity["id"]))
            .collect()
    };

    assert_eq!(found("HIRE%20slowly"), std::slice::from_ref(&post));
    assert_eq!(found("bob%20remote"), std::slice::from_ref(&comment));
    assert_eq!(found("great"), [comment]);
    assert!(found("pricing").is_empty());
    let counts = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/feed/counts?search=ship"));
    assert_eq!(counts.body, json!({ "high": 0, "medium": 1, "low": 0 }));
}

fn main() {
    support::people::run(
        8,
        &tests![
            saves_notes_and_removes_a_ref,
            refuses_what_is_no_post,
            saves_activities_links_and_texts_at_once,
            refuses_refs_that_cannot_be_saved,
            saves_files_and_changes_what_they_say,
            finds_activities_in_the_feed_by_their_words,
        ],
    );
}
