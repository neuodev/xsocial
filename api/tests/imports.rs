//! The import routes (src/imports.rs), over HTTP on the real build (packages/testing): a member's
//! local database, as their desktop sends it table by table, landing in an org whole and only
//! once however often it is sent, merged into what the org has already, kept apart from a second
//! org's copy, what cannot land left out with why, and the local settings filling what is not set
//! yet.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), and its local rows' ids
//! end in its own number, so the tests run at once without meeting.

use xsocial_testing::{self as support, tests};

use std::collections::BTreeMap;

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::Answer;
use support::people::{As, Person, Test, text};

/// When the local rows were made: 2026-09-21, a month before the tests.
const THEN: i64 = 1_790_000_000_000;

/// A 1×1 PNG, in base64.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAAAJRU5ErkJggg==";

/// A local database, as the desktop reads it, its ids ending in the test's number.
struct Local {
    n: u32,
}

impl Local {
    fn id(&self, name: &str) -> String {
        format!("{name}-{}", self.n)
    }

    /// Every table's rows, in the order the desktop sends them: Jane Doe, a lead, with a post of
    /// hers collected and written for, liked and commented on, a reply to the comment, a view of
    /// the importer's profile, a note; a blocked profile, a tag, a research and a ref; a chat
    /// with the agent (a question with a page and an image, a tool the app quit in the middle of,
    /// an answer showing the proposal, and a message showing a proposal that is gone), a saved
    /// page and an uploaded file.
    fn tables(&self) -> Vec<(&'static str, Vec<Value>)> {
        let id = |name: &str| self.id(name);
        let post = "https://www.linkedin.com/feed/update/urn:li:activity:7001";
        vec![
            (
                "leads",
                vec![json!({ "id": id("lead"), "linkedinUrl": "https://www.linkedin.com/in/jane-doe",
                             "name": "Jane Doe", "createdAt": THEN })],
            ),
            (
                "blocklist",
                vec![json!({ "id": id("blocked"),
                             "linkedinUrl": "https://www.linkedin.com/in/spam-bot",
                             "createdAt": THEN })],
            ),
            (
                "tags",
                vec![json!({ "id": id("tag"), "name": "Hiring", "description": "A job post.",
                             "priority": 0, "createdAt": THEN, "updatedAt": THEN })],
            ),
            (
                "notes",
                vec![json!({ "id": id("note"), "leadId": id("lead"), "text": "Met at a fair.",
                             "createdAt": THEN })],
            ),
            (
                "runs",
                vec![json!({ "id": id("run"), "trigger": "manual", "status": "succeeded",
                             "planned": 1,
                             "plannedTiers": { "fresh": 1, "active": 0, "quiet": 0, "dormant": 0 },
                             "startedAt": THEN, "finishedAt": THEN + 60_000 })],
            ),
            (
                "scrapes",
                vec![json!({ "id": id("scrape"), "runId": id("run"), "leadId": id("lead"),
                             "source": "posts", "status": "succeeded", "found": 1, "added": 1,
                             "costUsd": 0.002, "tier": "fresh", "startedAt": THEN,
                             "finishedAt": THEN + 30_000 })],
            ),
            (
                "usage",
                vec![json!({ "id": id("usage"), "runId": id("run"), "source": "posts",
                             "leads": 1, "active": 1, "budget": 100, "returned": 1,
                             "createdAt": THEN })],
            ),
            (
                "researches",
                vec![json!({ "id": id("research"), "profileUrl": "linkedin.com/in/omar-k",
                             "details": true, "posts": 10, "comments": 0, "returned": 7,
                             "costUsd": 0.018, "createdAt": THEN })],
            ),
            (
                "activities",
                vec![json!({ "id": id("post"), "leadId": id("lead"), "scrapeId": id("scrape"),
                             "kind": "post", "externalId": "7001", "url": post,
                             "text": "We're hiring!", "occurredAt": THEN - 3_600_000,
                             "raw": { "id": "7001", "shareUrn": "urn:li:share:8001" },
                             "summary": "منشور عن التوظيف.", "importance": "high",
                             "createdAt": THEN })],
            ),
            (
                "activity-tags",
                vec![json!({ "activityId": id("post"), "tagId": id("tag") })],
            ),
            (
                "proposals",
                vec![json!({ "id": id("proposal"), "activityId": id("post"), "kind": "comment",
                             "status": "written", "suggestedReaction": "like",
                             "suggestedAction": "comment", "suggestionReason": "Asks.",
                             "createdAt": THEN, "updatedAt": THEN })],
            ),
            (
                "choices",
                (1..=3)
                    .map(|position| {
                        json!({ "id": id(&format!("choice{position}")), "proposalId": id("proposal"),
                                "position": position, "text": format!("Choice {position}"),
                                "reason": "Why.", "pick": position == 2 })
                    })
                    .collect(),
            ),
            (
                "transcripts",
                vec![json!({ "proposalId": id("proposal"),
                             "body": { "system": "You are…", "attempts": [] },
                             "createdAt": THEN })],
            ),
            (
                "engagements",
                vec![
                    json!({ "id": id("liked"), "activityId": id("post"), "part": "reaction",
                            "reaction": "like", "source": "extension", "madeAt": THEN,
                            "createdAt": THEN }),
                    json!({ "id": id("commented"), "activityId": id("post"), "part": "comment",
                            "text": "Congrats!",
                            "linkedinUrn": "urn:li:comment:(urn:li:activity:7001,9001)",
                            "source": "manual", "madeAt": THEN, "createdAt": THEN }),
                ],
            ),
            (
                "schedules",
                vec![json!({ "id": id("schedule"), "proposalId": id("proposal"), "part": "repost",
                             "dueAt": THEN + 86_400_000, "status": "cancelled",
                             "createdAt": THEN, "updatedAt": THEN })],
            ),
            (
                "responses",
                vec![json!({ "id": id("reply"), "engagementId": id("commented"), "part": "reply",
                             "text": "Thanks!",
                             "linkedinUrn": "urn:li:comment:(urn:li:activity:7001,9002)",
                             "byName": "Jane Doe", "madeAt": THEN, "createdAt": THEN })],
            ),
            (
                "profile-views",
                vec![json!({ "id": id("view"), "leadId": id("lead"), "viewedAt": THEN,
                             "precision": 86_400_000, "createdAt": THEN })],
            ),
            (
                "refs",
                vec![json!({ "id": id("ref"), "urn": "urn:li:activity:7100",
                             "url": "https://www.linkedin.com/feed/update/urn:li:activity:7100",
                             "media": [], "pageUrl": "https://www.linkedin.com/feed/",
                             "createdAt": THEN, "updatedAt": THEN })],
            ),
            (
                "chats",
                vec![json!({ "id": id("chat"), "title": "Which leads posted today?",
                             "sessionId": "session-1", "createdAt": THEN,
                             "updatedAt": THEN + 3_000 })],
            ),
            (
                "messages",
                vec![
                    json!({ "id": id("asked"), "chatId": id("chat"), "role": "user",
                            "text": "Which leads posted today?", "pageTitle": "Jane Doe | LinkedIn",
                            "pageUrl": "https://www.linkedin.com/in/jane-doe/",
                            "createdAt": THEN }),
                    json!({ "id": id("tool"), "chatId": id("chat"), "role": "tool",
                            "text": "list_leads", "toolInput": { "search": "jane" },
                            "toolStatus": "running", "createdAt": THEN + 1_000 }),
                    json!({ "id": id("answered"), "chatId": id("chat"), "role": "claude",
                            "text": "Jane did.", "proposalId": id("proposal"),
                            "createdAt": THEN + 2_000 }),
                    json!({ "id": id("ghost"), "chatId": id("chat"), "role": "claude",
                            "text": "And this one.", "proposalId": id("gone"),
                            "createdAt": THEN + 3_000 }),
                ],
            ),
            (
                "message-images",
                vec![json!({ "id": id("image"), "messageId": id("asked"), "position": 0,
                             "mediaType": "image/png", "data": PIXEL })],
            ),
            (
                "links",
                vec![json!({ "id": id("link"), "url": "https://janedoe.com/about",
                             "title": "About", "file": format!("{}.md", id("link")),
                             "fetchedAt": THEN, "createdAt": THEN, "data": "IyBBYm91dA==" })],
            ),
            (
                "files",
                vec![json!({ "name": format!("cv-{}.md", self.n), "data": "IyBDVg==" })],
            ),
        ]
    }

    /// The local ids of `rows`, as a check asks about them: an activity's tag by its two ids, a
    /// transcript by its proposal's, a file by its name.
    fn ids(rows: &[Value]) -> Vec<String> {
        rows.iter()
            .map(
                |row| match (row.get("id"), row.get("tagId"), row.get("name")) {
                    (Some(id), _, _) => text(id),
                    (None, Some(tag), _) => format!("{}:{}", text(&row["activityId"]), text(tag)),
                    (None, None, Some(name)) => text(name),
                    (None, None, None) => text(&row["proposalId"]),
                },
            )
            .collect()
    }
}

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Importing {
    fn import(&self, org: &str, device: &str) -> String;
    fn send(&self, org: &str, import: &str, table: &str, rows: Vec<Value>) -> Answer;
    fn send_all(&self, org: &str, import: &str, local: &Local) -> BTreeMap<String, Value>;
    fn missing(&self, org: &str, import: &str, local: &Local) -> Vec<String>;
    fn list(&self, path: &str, field: &str) -> Vec<Value>;
}

impl Importing for As<'_> {
    /// Starts (or resumes) the user's import into `org` from `device`, and its id.
    fn import(&self, org: &str, device: &str) -> String {
        let started = self.post(
            &format!("/v1/orgs/{org}/imports"),
            json!({ "device": device }),
        );
        assert_eq!(started.status, StatusCode::OK, "{started:?}");
        text(&started.body["id"])
    }

    fn send(&self, org: &str, import: &str, table: &str, rows: Vec<Value>) -> Answer {
        let last = Local::ids(&rows)
            .last()
            .cloned()
            .unwrap_or_else(|| "none".to_string());
        self.post(
            &format!("/v1/orgs/{org}/imports/{import}/rows"),
            json!({ "table": table, "last": last, "rows": rows }),
        )
    }

    /// Sends every table of `local`, and what came of each, by table.
    fn send_all(&self, org: &str, import: &str, local: &Local) -> BTreeMap<String, Value> {
        local
            .tables()
            .into_iter()
            .map(|(table, rows)| {
                let landing = self.send(org, import, table, rows);
                assert_eq!(landing.status, StatusCode::OK, "{table}: {landing:?}");
                (table.to_string(), landing.body)
            })
            .collect()
    }

    /// The local rows of each table the org lacks: none, once all landed.
    fn missing(&self, org: &str, import: &str, local: &Local) -> Vec<String> {
        local
            .tables()
            .into_iter()
            .flat_map(|(table, rows)| {
                let checked = self.post(
                    &format!("/v1/orgs/{org}/imports/{import}/check"),
                    json!({ "table": table, "ids": Local::ids(&rows) }),
                );
                assert_eq!(checked.status, StatusCode::OK, "{table}: {checked:?}");
                checked.body["missing"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| format!("{table}:{}", text(id)))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn list(&self, path: &str, field: &str) -> Vec<Value> {
        let answer = self.get(path);
        assert_eq!(answer.status, StatusCode::OK, "{path}: {answer:?}");
        answer.body[field].as_array().cloned().unwrap_or_default()
    }
}

/// Jane and her org.
fn jane_at_acme(test: &Test) -> (Person, String) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    (jane, org)
}

/// Every table lands, the importer's own, and a check finds none missing; sent again, nothing
/// changes; started again from the same device, it resumes where it was.
fn imports_every_table_once_however_often_it_is_sent(test: &Test) {
    let (jane, org) = jane_at_acme(test);
    let local = Local { n: test.n };
    let import = test.by(&jane).import(&org, "Jane's Mac");

    let landings = test.by(&jane).send_all(&org, &import, &local);

    for (table, landing) in &landings {
        assert_eq!(landing["skipped"], json!([]), "{table}");
        assert_eq!(landing["merged"], 0, "{table}");
    }
    assert!(test.by(&jane).missing(&org, &import, &local).is_empty());
    let leads = test
        .by(&jane)
        .list(&format!("/v1/orgs/{org}/leads"), "leads");
    assert_eq!(leads.len(), 1);
    assert_eq!(
        (&leads[0]["id"], &leads[0]["ownerId"]),
        (&json!(local.id("lead")), &json!(jane.id))
    );
    let post = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{}", local.id("post")));
    assert_eq!(post.status, StatusCode::OK, "{post:?}");
    assert_eq!(post.body["tags"], json!(["Hiring"]));
    assert_eq!(post.body["proposalStatus"], "written");
    let proposal = local.id("proposal");
    let written = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals/{proposal}"));
    assert_eq!(written.body["choices"].as_array().unwrap().len(), 3);
    let transcript = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals/{proposal}/transcript"));
    assert_eq!(
        transcript.body,
        json!({ "system": "You are…", "attempts": [] })
    );
    let engagements = format!("/v1/orgs/{org}/activities/{}/engagements", local.id("post"));
    assert_eq!(test.by(&jane).list(&engagements, "engagements").len(), 2);
    let blacklist = test
        .by(&jane)
        .list(&format!("/v1/orgs/{org}/blacklist"), "blacklisted");
    assert_eq!(blacklist.len(), 1, "{blacklist:?}");
    // The chat, its session on the device the import came from; the tool the app quit in the
    // middle of failed; the answer shows the proposal, and the one whose proposal is gone none.
    let chat = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/chats/{}", local.id("chat")));
    assert_eq!(chat.status, StatusCode::OK, "{chat:?}");
    assert_eq!(
        chat.body["session"],
        json!({ "id": "session-1", "device": "Jane's Mac" })
    );
    let messages = chat.body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0]["page"]["title"], "Jane Doe | LinkedIn");
    assert_eq!(messages[1]["toolStatus"], "failed");
    assert_eq!(messages[2]["proposalId"], json!(proposal));
    assert_eq!(messages[3]["proposalId"], Value::Null);
    let image = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/images/{}", local.id("image")));
    assert_eq!(
        image.body,
        json!({ "mediaType": "image/png", "data": PIXEL })
    );
    let kept = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/knowledge"))
        .body;
    assert_eq!(kept["files"][0]["name"], json!(format!("cv-{}.md", test.n)));
    assert_eq!(kept["files"][0]["bytes"], 4);
    assert_eq!(
        kept["links"][0]["file"],
        json!(format!("{}.md", local.id("link")))
    );
    let page = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/links/{}/body", local.id("link")));
    assert_eq!(page.body["data"], "IyBBYm91dA==");

    // Again, from the start: the same rows, nothing more.
    let resumed = test.by(&jane).import(&org, "Jane's Mac");
    assert_eq!(resumed, import);
    test.by(&jane).send_all(&org, &import, &local);
    assert_eq!(
        test.by(&jane)
            .list(&format!("/v1/orgs/{org}/leads"), "leads")
            .len(),
        1
    );
    assert_eq!(test.by(&jane).list(&engagements, "engagements").len(), 2);
    let progress = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/imports/{import}"));
    let leads_progress = progress.body["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|table| table["name"] == "leads")
        .cloned()
        .unwrap();
    assert_eq!(
        leads_progress,
        json!({ "name": "leads", "last": local.id("lead"), "sent": 2 })
    );

    let finished = test.by(&jane).post(
        &format!("/v1/orgs/{org}/imports/{import}/finish"),
        json!({}),
    );
    assert_eq!(finished.status, StatusCode::OK, "{finished:?}");
    assert_eq!(finished.body["status"], "done");
    let after = test
        .by(&jane)
        .send(&org, &import, "leads", local.tables()[0].1.clone());
    assert_eq!(after.status, StatusCode::CONFLICT, "done");

    // The post's Apify item went to R2: the publisher finds where the post is from it.
    let publora_key = format!("key-imported-{}", test.n);
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": publora_key }),
    );
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/me/settings"),
        json!({ "publoraPlatform": "linkedin-jane" }),
    );
    let liked_post = test.by(&jane).post(
        &format!(
            "/v1/orgs/{org}/activities/{}/schedules?now=true",
            local.id("post")
        ),
        json!({ "reaction": "celebrate", "repost": false, "comment": null }),
    );
    assert_eq!(liked_post.status, StatusCode::OK, "{liked_post:?}");
    // The key's accounts were read as it was saved (src/socials.rs); the reaction came after.
    let requests_sent = test.api.publora.sent_with(&publora_key);
    let reaction_sent = requests_sent
        .iter()
        .find(|request| request.path == "linkedin-reactions")
        .unwrap_or_else(|| panic!("no reaction among {requests_sent:?}"));
    assert_eq!(reaction_sent.body["postedId"], "urn:li:share:8001");
}

/// What the org has already, under its own ids, takes the local rows' place: the lead (which
/// keeps its owner), the tag; the rows that point at them point at the org's.
fn merges_into_what_the_org_has_already(test: &Test) {
    let omar = test.person("omar");
    let org = test.by(&omar).org("Globex");
    let theirs = test.by(&omar).add_lead(&org, "jane-doe");
    let tag = test.by(&omar).post(
        &format!("/v1/orgs/{org}/tags"),
        json!({ "name": "hiring", "description": "Jobs." }),
    );
    assert_eq!(tag.status, StatusCode::CREATED, "{tag:?}");
    let jane = test.person("jane");
    let code = test.by(&omar).invite(&org, &test.email("jane"), "member");
    assert_eq!(test.by(&jane).join(&code).status, StatusCode::OK);
    let local = Local { n: test.n };
    let import = test.by(&jane).import(&org, "Jane's Mac");

    let landings = test.by(&jane).send_all(&org, &import, &local);

    assert_eq!(landings["leads"]["merged"], 1);
    assert_eq!(landings["tags"]["merged"], 1);
    assert!(test.by(&jane).missing(&org, &import, &local).is_empty());
    let leads = test
        .by(&jane)
        .list(&format!("/v1/orgs/{org}/leads"), "leads");
    assert_eq!(leads.len(), 1);
    assert_eq!(
        (&leads[0]["id"], &leads[0]["ownerId"]),
        (&json!(theirs), &json!(omar.id)),
        "the org's lead, its owner's still"
    );
    let post = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{}", local.id("post")));
    assert_eq!(post.body["leadId"], json!(theirs));
    assert_eq!(post.body["tags"], json!(["hiring"]), "the org's tag");
}

/// What cannot land is left out, with why, and counts as accounted for: a blocked link that is
/// no profile, a note on a lead not imported, or on one never sent.
fn leaves_out_what_cannot_land_with_why(test: &Test) {
    let (jane, org) = jane_at_acme(test);
    let local = Local { n: test.n };
    let import = test.by(&jane).import(&org, "Jane's Mac");
    let lead =
        |id: &str, url: &str| json!({ "id": local.id(id), "linkedinUrl": url, "createdAt": THEN });
    let note = |id: &str, lead: &str| json!({ "id": local.id(id), "leadId": local.id(lead), "text": "A note.", "createdAt": THEN });

    let leads = test.by(&jane).send(
        &org,
        &import,
        "leads",
        vec![lead("elsewhere", "https://example.com/jane")],
    );
    let notes = test.by(&jane).send(
        &org,
        &import,
        "notes",
        vec![note("orphan", "elsewhere"), note("stray", "never-sent")],
    );

    assert_eq!(
        leads.body["skipped"],
        json!([{ "id": local.id("elsewhere"),
                 "reason": "not a LinkedIn profile: https://example.com/jane" }])
    );
    assert_eq!(
        notes.body["skipped"],
        json!([
            { "id": local.id("orphan"), "reason": "its lead was not imported" },
            { "id": local.id("stray"), "reason": "its lead is not in the import" },
        ])
    );
    let checked = test.by(&jane).post(
        &format!("/v1/orgs/{org}/imports/{import}/check"),
        json!({ "table": "notes", "ids": [local.id("orphan"), local.id("stray"), local.id("unsent")] }),
    );
    assert_eq!(checked.body["missing"], json!([local.id("unsent")]));

    // A saved page gone from the disk, a hidden file, and a file that is no base64.
    let links = test.by(&jane).send(
        &org,
        &import,
        "links",
        vec![
            json!({ "id": local.id("lost"), "url": "https://janedoe.com/cv",
                     "file": format!("{}.pdf", local.id("lost")), "fetchedAt": THEN,
                     "createdAt": THEN, "data": null }),
        ],
    );
    let files = test.by(&jane).send(
        &org,
        &import,
        "files",
        vec![
            json!({ "name": ".env", "data": "S0VZPTE=" }),
            json!({ "name": "notes.md", "data": "not base64!" }),
        ],
    );
    assert_eq!(
        links.body["skipped"],
        json!([{ "id": local.id("lost"), "reason": "its saved page is gone from the disk" }])
    );
    assert_eq!(
        files.body["skipped"],
        json!([
            { "id": ".env", "reason": ".env is no plain file name" },
            { "id": "notes.md", "reason": "its bytes are not valid base64" },
        ])
    );

    let refused = test
        .by(&jane)
        .send(&org, &import, "notes", vec![json!({ "id": "x" })]);
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    let too_many = test
        .by(&jane)
        .send(&org, &import, "notes", vec![note("n", "lead"); 501]);
    assert_eq!(too_many.status, StatusCode::BAD_REQUEST);
}

/// The same local database imported into a second org lands there under ids of its own, apart
/// from the first's; and another member's import is not theirs to see.
fn imports_into_a_second_org_apart_from_the_first(test: &Test) {
    let (jane, first) = jane_at_acme(test);
    let second = test.by(&jane).org("Initech");
    let local = Local { n: test.n };
    let into_first = test.by(&jane).import(&first, "Jane's Mac");
    test.by(&jane).send_all(&first, &into_first, &local);
    let into_second = test.by(&jane).import(&second, "Jane's Mac");

    test.by(&jane).send_all(&second, &into_second, &local);

    assert!(
        test.by(&jane)
            .missing(&second, &into_second, &local)
            .is_empty()
    );
    let leads = test
        .by(&jane)
        .list(&format!("/v1/orgs/{second}/leads"), "leads");
    assert_eq!(leads.len(), 1);
    let lead = text(&leads[0]["id"]);
    assert_ne!(lead, local.id("lead"));
    let feed = test
        .by(&jane)
        .list(&format!("/v1/orgs/{second}/feed"), "activities");
    assert_eq!(feed.len(), 1);
    assert_ne!(feed[0]["id"], json!(local.id("post")));
    assert_eq!(feed[0]["leadId"], json!(lead));
    assert_eq!(feed[0]["tags"], json!(["Hiring"]));

    let omar = test.person("omar");
    let code = test.by(&jane).invite(&first, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{first}/imports/{into_first}"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// The local settings fill what the org and the importer have not set yet, and only that: a
/// second import changes nothing.
fn fills_the_settings_not_set_yet(test: &Test) {
    let (jane, org) = jane_at_acme(test);
    let settings = json!({
        "runBudgetCents": 300, "collectComments": true, "autoRunSince": 0,
        "importance": { "high": "A launch.", "medium": null, "low": null },
        "instructions": "Write as me.", "model": "claude-opus-5-5", "effort": "max",
        "dailyLimit": 3, "autoReact": true, "autoRepost": false, "scheduling": true,
        "advanced": false, "publoraPlatform": "linkedin-jane",
        "apifyToken": "apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6",
        "publoraKey": "publora-key-of-jane",
    });
    let fill = |device: &str| {
        let import = test.by(&jane).import(&org, device);
        test.by(&jane).put(
            &format!("/v1/orgs/{org}/imports/{import}/settings"),
            settings.clone(),
        )
    };

    let first = fill("Jane's Mac");
    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(
        first.body,
        json!({ "org": true, "member": true, "secrets": ["apify-token", "publora-key"] })
    );
    let org_settings = test.by(&jane).get(&format!("/v1/orgs/{org}/settings"));
    assert_eq!(org_settings.body["runBudgetCents"], 300);
    assert_eq!(
        org_settings.body["secrets"]["apifyToken"],
        "apify_api_4b…NoP6"
    );
    let own = test.by(&jane).get(&format!("/v1/orgs/{org}/me/settings"));
    assert_eq!(
        (&own.body["model"], &own.body["publoraPlatform"]),
        (&json!("claude-opus-5-5"), &json!("linkedin-jane"))
    );
    let strategy = test.by(&jane).get(&format!("/v1/orgs/{org}/me/strategy"));
    assert_eq!(
        (
            &strategy.body["strategy"]["instructions"],
            &strategy.body["version"]["number"]
        ),
        (&json!("Write as me."), &json!(1)),
        "the instructions, the first version of the strategy"
    );

    let second = fill("Jane's PC");
    assert_eq!(
        second.body,
        json!({ "org": false, "member": false, "secrets": [] })
    );
}

/// A run the device left running lands past its lease, last heard as it started: the next read
/// of the runs ends it then, rather than failing (it ended with no finish before, which the table
/// refused, every read of the runs a 500).
fn ends_a_run_left_running_at_its_start(test: &Test) {
    let (jane, org) = jane_at_acme(test);
    let local = Local { n: test.n };
    let import = test.by(&jane).import(&org, "Jane's Mac");
    let running = json!({ "id": local.id("cut"), "trigger": "manual", "status": "running",
                          "planned": 3, "startedAt": THEN });

    let landing = test.by(&jane).send(&org, &import, "runs", vec![running]);
    let runs = test.by(&jane).get(&format!("/v1/orgs/{org}/runs"));

    assert_eq!(landing.status, StatusCode::OK, "{landing:?}");
    assert_eq!(runs.status, StatusCode::OK, "{runs:?}");
    let run = &runs.body["runs"][0];
    assert_eq!(run["id"], json!(local.id("cut")));
    assert_ne!(run["status"], "running");
    assert_eq!(run["finishedAt"], json!(THEN));
}

fn main() {
    support::people::run(
        14,
        &tests![
            imports_every_table_once_however_often_it_is_sent,
            merges_into_what_the_org_has_already,
            leaves_out_what_cannot_land_with_why,
            imports_into_a_second_org_apart_from_the_first,
            fills_the_settings_not_set_yet,
            ends_a_run_left_running_at_its_start,
        ],
    );
}
