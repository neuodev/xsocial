//! The routes on each member's chats with the agent and what the agent knows of them
//! (src/chats.rs, src/knowledge.rs), called over HTTP on the real build (packages/testing): what
//! each does, and that a member's are theirs alone.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

/// The first 8 bytes of a PDF ("%PDF-1.4"), in base64.
const DECK: &str = "JVBERi0xLjQ=";

/// A 1×1 PNG, in base64.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// What these tests ask the API, as one person.
trait Chatting {
    fn chat(&self, org: &str) -> String;
    fn say(&self, org: &str, chat: &str, body: Value) -> Value;
}

impl Chatting for As<'_> {
    /// Starts a chat in `org`, and its id.
    fn chat(&self, org: &str) -> String {
        let started = self.post(&format!("/v1/orgs/{org}/chats"), json!({}));
        assert_eq!(started.status, StatusCode::CREATED, "{started:?}");
        assert_eq!(started.body["title"], Value::Null);
        text(&started.body["id"])
    }

    /// Adds the message `body` to the chat, and the message.
    fn say(&self, org: &str, chat: &str, body: Value) -> Value {
        let said = self.post(&format!("/v1/orgs/{org}/chats/{chat}/messages"), body);
        assert_eq!(said.status, StatusCode::CREATED, "{said:?}");
        said.body
    }
}

/// A chat named by its first message, which carries an image and a page; the agent's answer
/// after a tool call it made, ended with what it returned; and the session it ran in.
fn keeps_a_chat_with_its_messages_tools_and_images(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let chat = test.by(&jane).chat(&org);

    let asked = test.by(&jane).say(
        &org,
        &chat,
        json!({
            "role": "user",
            "text": "  Which leads posted today?\nAnd yesterday  ",
            "page": { "title": "Jane Doe | LinkedIn", "url": "https://www.linkedin.com/in/jane-doe/" },
            "images": [{ "mediaType": "image/png", "data": PIXEL }],
            "files": [{ "name": " Q3 deck.pdf ", "mediaType": "application/pdf", "data": DECK }],
            "attachments": [{ "kind": "idea", "id": "i1", "body": "# Why we hire slowly",
                              "tags": ["Hiring"], "takenAt": 1 }],
        }),
    );
    let tool = test.by(&jane).post(
        &format!("/v1/orgs/{org}/chats/{chat}/tools"),
        json!({ "name": "list_leads", "input": { "search": "jane" } }),
    );
    let tool_id = text(&tool.body["id"]);
    let ended = test.by(&jane).put(
        &format!("/v1/orgs/{org}/messages/{tool_id}/tool"),
        json!({ "status": "done", "output": "{\"leads\":[]}",
                "attachments": [{ "kind": "publication", "id": "g1", "status": "draft",
                                  "content": "Hiring is a team sport.", "channels": [],
                                  "scheduledAt": null, "firstComment": null, "files": [],
                                  "tags": [], "takenAt": 1 }] }),
    );
    test.by(&jane).say(
        &org,
        &chat,
        json!({ "role": "claude", "text": "None today." }),
    );
    let session = test.by(&jane).put(
        &format!("/v1/orgs/{org}/chats/{chat}/session"),
        json!({ "id": "s1", "device": "Jane's Mac" }),
    );

    assert_eq!(asked["text"], "Which leads posted today?\nAnd yesterday");
    assert_eq!(asked["page"]["title"], "Jane Doe | LinkedIn");
    // The idea it referenced, kept as it stood when sent.
    assert_eq!(asked["attachments"][0]["kind"], "idea");
    assert_eq!(asked["attachments"][0]["body"], "# Why we hire slowly");
    assert_eq!(tool.body["toolStatus"], "running");
    assert_eq!(ended.status, StatusCode::NO_CONTENT);
    assert_eq!(session.status, StatusCode::NO_CONTENT);
    let shown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/chats/{chat}"))
        .body;
    assert_eq!(shown["chat"]["title"], "Which leads posted today?");
    assert_eq!(
        shown["session"],
        json!({ "id": "s1", "device": "Jane's Mac" })
    );
    let roles: Vec<&Value> = shown["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| &message["role"])
        .collect();
    assert_eq!(roles, [&json!("user"), &json!("tool"), &json!("claude")]);
    assert_eq!(shown["messages"][1]["toolOutput"], "{\"leads\":[]}");
    // What the tool made, kept as it stood; nothing on the agent's answer.
    assert_eq!(
        shown["messages"][1]["attachments"][0]["content"],
        "Hiring is a team sport."
    );
    assert_eq!(shown["messages"][2]["attachments"], json!([]));
    assert_eq!(
        shown["messages"][1]["toolInput"],
        json!({ "search": "jane" })
    );
    let image = text(&shown["messages"][0]["images"][0]["id"]);
    let read = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/images/{image}"));
    assert_eq!(
        read.body,
        json!({ "mediaType": "image/png", "data": PIXEL })
    );
    // The file sent with it, listed by its name (trimmed), type and size, and read back whole.
    let file = &shown["messages"][0]["files"][0];
    assert_eq!(file["name"], "Q3 deck.pdf");
    assert_eq!(file["bytes"], 8);
    let deck = test.by(&jane).get(&format!(
        "/v1/orgs/{org}/message-files/{}",
        text(&file["id"])
    ));
    assert_eq!(
        deck.body,
        json!({ "name": "Q3 deck.pdf", "mediaType": "application/pdf", "data": DECK })
    );
    assert_eq!(shown["messages"][2]["files"], json!([]));
    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/chats")).body;
    assert_eq!(listed["chats"][0]["id"], json!(chat));
}

/// An empty message, an image Claude can't read, a file named with a folder, or a tool ended
/// twice is refused; a chat, its images, its files and its tool calls are their member's alone; a
/// deleted chat is gone.
fn refuses_what_cannot_be_kept_and_keeps_chats_to_their_member(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let chat = test.by(&jane).chat(&org);
    let path = format!("/v1/orgs/{org}/chats/{chat}/messages");

    let empty = test
        .by(&jane)
        .post(&path, json!({ "role": "user", "text": "  " }));
    let drawing = test.by(&jane).post(
        &path,
        json!({ "role": "user", "text": "This?", "images": [{ "mediaType": "image/svg+xml", "data": PIXEL }] }),
    );
    let foldered = test.by(&jane).post(
        &path,
        json!({ "role": "user", "text": "This?",
                "files": [{ "name": "notes/q3.md", "mediaType": "text/markdown", "data": DECK }] }),
    );
    let with_file = test.by(&jane).say(
        &org,
        &chat,
        json!({ "role": "user", "text": "This?",
                "files": [{ "name": "q3.md", "mediaType": "text/markdown", "data": DECK }] }),
    );
    let theirs = test
        .by(&omar)
        .post(&path, json!({ "role": "user", "text": "Hi" }));
    let shown = test.by(&omar).get(&format!("/v1/orgs/{org}/chats/{chat}"));
    let their_file = test.by(&omar).get(&format!(
        "/v1/orgs/{org}/message-files/{}",
        text(&with_file["files"][0]["id"])
    ));
    let tool = test.by(&jane).post(
        &format!("/v1/orgs/{org}/chats/{chat}/tools"),
        json!({ "name": "get_status", "input": {} }),
    );
    let tool_id = text(&tool.body["id"]);
    let end = |by: &As, status: &str| {
        by.put(
            &format!("/v1/orgs/{org}/messages/{tool_id}/tool"),
            json!({ "status": status, "output": "…" }),
        )
        .status
    };

    assert_eq!(empty.status, StatusCode::BAD_REQUEST);
    assert_eq!(drawing.status, StatusCode::BAD_REQUEST);
    assert_eq!(foldered.status, StatusCode::BAD_REQUEST);
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
    assert_eq!(shown.status, StatusCode::NOT_FOUND);
    assert_eq!(their_file.status, StatusCode::NOT_FOUND);
    assert_eq!(end(&test.by(&omar), "done"), StatusCode::NOT_FOUND);
    assert_eq!(end(&test.by(&jane), "running"), StatusCode::BAD_REQUEST);
    assert_eq!(end(&test.by(&jane), "failed"), StatusCode::NO_CONTENT);
    assert_eq!(
        end(&test.by(&jane), "done"),
        StatusCode::NOT_FOUND,
        "ended already"
    );
    assert_eq!(
        test.by(&omar).get(&format!("/v1/orgs/{org}/chats")).body["chats"],
        json!([])
    );
    let deleted = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/chats/{chat}"));
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/chats/{chat}"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// A file uploaded, replaced, read back and forgotten; a page saved, saved again under the same
/// id, read back and forgotten; a member's knowledge is theirs alone, and a name with a folder
/// is refused.
fn keeps_what_the_agent_knows_of_each_member(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let files = format!("/v1/orgs/{org}/files");
    let upload = |data: &str| {
        test.by(&jane)
            .put(&files, json!({ "name": "cv notes.md", "data": data }))
    };

    let first = upload("IyBDVg==");
    let again = upload("IyBDViAy");
    let read = test.by(&jane).get(&format!("{files}?name=cv%20notes.md"));
    let foldered = test
        .by(&jane)
        .put(&files, json!({ "name": "../cv.md", "data": "IyBDVg==" }));
    let link = |title: &str| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/links"),
            json!({ "url": "https://janedoe.com/about", "title": title, "extension": "md",
                    "fetchedAt": 1, "data": "IyBBYm91dA==" }),
        )
    };
    let saved = link("About");
    let refreshed = link("About Jane");
    let id = text(&saved.body["id"]);

    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(again.body["bytes"], 6);
    assert_eq!(read.body["data"], "IyBDViAy");
    assert_eq!(foldered.status, StatusCode::BAD_REQUEST);
    assert_eq!(saved.body["file"], json!(format!("{id}.md")));
    assert_eq!(refreshed.body["id"], json!(id));
    assert_eq!(refreshed.body["title"], "About Jane");
    let kept = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/knowledge"))
        .body;
    assert_eq!(kept["files"][0]["name"], "cv notes.md");
    assert_eq!(kept["links"].as_array().map(Vec::len), Some(1));
    let theirs = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/knowledge"))
        .body;
    assert_eq!(theirs, json!({ "files": [], "links": [] }));
    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/links/{id}/body"))
            .status,
        StatusCode::NOT_FOUND
    );
    let body = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/links/{id}/body"));
    assert_eq!(body.body["data"], "IyBBYm91dA==");
    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/links/{id}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("{files}?name=cv%20notes.md"))
            .status,
        StatusCode::NO_CONTENT
    );
    let left = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/knowledge"))
        .body;
    assert_eq!(left, json!({ "files": [], "links": [] }));
}

/// A chat compacted keeps the summary as a message of its own, with the tokens before and after,
/// in its place among the others; the tokens come with a compaction, and only with one.
fn keeps_a_compaction_with_its_tokens(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let chat = test.by(&jane).chat(&org);
    let messages = format!("/v1/orgs/{org}/chats/{chat}/messages");
    test.by(&jane)
        .say(&org, &chat, json!({ "role": "user", "text": "/compact" }));

    let compacted = test.by(&jane).say(
        &org,
        &chat,
        json!({ "role": "compaction", "text": "1. Primary request: list the leads.",
                "compacted": { "before": 26666, "after": 6760 } }),
    );

    assert_eq!(compacted["role"], "compaction");
    assert_eq!(
        compacted["compacted"],
        json!({ "before": 26666, "after": 6760 })
    );
    let shown = test.by(&jane).get(&format!("/v1/orgs/{org}/chats/{chat}"));
    assert_eq!(
        shown.body["messages"][1]["text"],
        "1. Primary request: list the leads."
    );
    assert_eq!(
        shown.body["messages"][0]["compacted"],
        Value::Null,
        "not a compaction"
    );
    for refused in [
        json!({ "role": "compaction", "text": "The chat so far." }),
        json!({ "role": "claude", "text": "Hi.", "compacted": { "before": 1, "after": 1 } }),
    ] {
        let answer = test.by(&jane).post(&messages, refused.clone());
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }
}

/// A reader of a chat reads only what changed since it last read it: the messages after the last
/// it has, and its tool calls still running as they stand now; another's chat is a 404, and too
/// many to read again a 400.
fn reads_only_what_changed_since_the_last_read(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let chat = test.by(&jane).chat(&org);
    let changed = |query: &str| {
        let answer = test
            .by(&jane)
            .get(&format!("/v1/orgs/{org}/chats/{chat}/messages{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| {
                format!(
                    "{} {}",
                    message["text"].as_str().unwrap(),
                    message["toolStatus"]
                )
            })
            .collect::<Vec<_>>()
    };

    test.by(&jane).say(
        &org,
        &chat,
        json!({ "role": "user", "text": "Tag my leads" }),
    );
    let tool = test.by(&jane).post(
        &format!("/v1/orgs/{org}/chats/{chat}/tools"),
        json!({ "name": "tag_leads", "input": {} }),
    );
    let tool_id = text(&tool.body["id"]);
    let everything = changed("");
    let titled = test.by(&jane).get(&format!(
        "/v1/orgs/{org}/chats/{chat}/messages?after={tool_id}"
    ));
    assert_eq!(
        titled.body["chat"]["title"], "Tag my leads",
        "the chat as it stands"
    );
    let still_running = changed(&format!("?after={tool_id}&refresh={tool_id}"));
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/messages/{tool_id}/tool"),
        json!({ "status": "done", "output": "{}" }),
    );
    let answer = test
        .by(&jane)
        .say(&org, &chat, json!({ "role": "claude", "text": "Tagged." }));
    let ended_and_answered = changed(&format!("?after={tool_id}&refresh={tool_id}"));
    let nothing_new = changed(&format!("?after={}", text(&answer["id"])));

    assert_eq!(everything, ["Tag my leads null", "tag_leads \"running\""]);
    assert_eq!(still_running, ["tag_leads \"running\""]);
    assert_eq!(ended_and_answered, ["tag_leads \"done\"", "Tagged. null"]);
    assert!(nothing_new.is_empty());

    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let theirs = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/chats/{chat}/messages"));
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
    let too_many = vec!["m"; 101].join(",");
    let refused = test.by(&jane).get(&format!(
        "/v1/orgs/{org}/chats/{chat}/messages?refresh={too_many}"
    ));
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

fn main() {
    support::people::run(
        15,
        &tests![
            keeps_a_chat_with_its_messages_tools_and_images,
            reads_only_what_changed_since_the_last_read,
            keeps_a_compaction_with_its_tokens,
            refuses_what_cannot_be_kept_and_keeps_chats_to_their_member,
            keeps_what_the_agent_knows_of_each_member,
        ],
    );
}
