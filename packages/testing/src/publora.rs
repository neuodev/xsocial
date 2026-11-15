//! A stand-in for Publora's API, for the publisher's and the publications' tests
//! (tests/publisher.rs, tests/publications.rs): a small HTTP server on a free port of this
//! machine, which the tests' API sends to instead of Publora (`PUBLORA_URL`), so nothing reaches
//! Publora or LinkedIn. It answers as Publora does (https://docs.publora.com), keeps the post
//! groups drafted with each key as Publora would, and keeps every request, for a test to check
//! what was sent.
//!
//! Each test gives its org a key of its own, and reads back only what was sent with it
//! ([`Publora::sent_with`]), the webhooks apart ([`Publora::webhooks_with`]). A key
//! `lapsed-…` reads its accounts but is refused (401) everything else. A key
//! `refuse-<code>` is refused with that status, as Publora refuses: `refuse-429` is LinkedIn
//! limiting the account, `{ "error": "LINKEDIN_RATE_LIMITED", "retryAfter": 7200 }`
//! ([`LIMITED_FOR`]); a suffix tells one test's key from another's (`refuse-429-account`).
//!
//! | request                                | answer                                                    |
//! | -------------------------------------- | --------------------------------------------------------- |
//! | GET /api/v1/platform-connections       | `linkedin-jane`, `twitter-jane`, and `myspace-jane`, on a platform we don't publish to; with a key holding `agency`, `linkedin-tom` too (Jane reached by two keys) |
//! | POST /api/v1/linkedin-reactions        | `{ "success": true }`                                     |
//! | DELETE /api/v1/linkedin-reactions      | `{ "success": true }`                                     |
//! | POST /api/v1/linkedin-reshare          | `{ "reshare": { "id": "urn:li:share:9001" } }`            |
//! | POST /api/v1/linkedin-comments         | `{ "comment": { "commentUrn": "urn:li:comment:(<post>,9002)" } }` |
//! | POST /api/v1/create-post               | a draft `g<n>`, kept: `{ "postGroupId": "g1", "scheduledTime": null }` |
//! | GET /api/v1/get-post/<id>              | the group, one post per channel; 404 for none             |
//! | GET /api/v1/list-posts?page=&limit=&status=&sortBy=&fromDate=&toDate= | the key's groups, the latest first (soonest first by `sortBy=scheduledTime`), timed within the dates when given, with `pagination` |
//! | PUT /api/v1/update-post/<id>           | the parts given replaced, `status`/`scheduledTime` too; `publishNow` publishes it; 400 `POST_NOT_EDITABLE` for one published |
//! | DELETE /api/v1/delete-post/<id>        | `{ "success": true }`; 404 for none                       |
//! | POST /api/v1/get-upload-url            | a medium `m<n>` uploading, and where to put its bytes (here) |
//! | PUT /upload/<media>                    | its bytes taken                                           |
//! | POST /api/v1/complete-media/<media>    | the medium ready                                          |
//! | DELETE /api/v1/media/<media>           | the medium taken off; 404 for none                        |
//! | POST /api/v1/webhooks                  | a webhook `w<n>` (201), its secret `secret-w<n>`, kept: [`Publora::webhooks_with`] |
//! | DELETE /api/v1/webhooks/<id>           | `{ "success": true }`; 404 for none                       |
//! | POST /api/v1/linkedin-post-statistics, post-statistics, linkedin-account-statistics, linkedin-followers, profile-statistics | the same figures each time ([`statistics`]); 403 `ANALYTICS_PLAN_REQUIRED` for a key `starter-…` |
//!
//! A group published (`publishNow`, [`Publora::publish`]) has an id on each platform, in its
//! form ([`posted_id`]), as get-post answers it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

/// How long, in seconds, a `refuse-429` key's limit asks the account to wait, as Publora's
/// `retryAfter`: two hours.
pub const LIMITED_FOR: i64 = 2 * 60 * 60;

/// One request Publora was sent.
#[derive(Debug, Clone)]
pub struct Sent {
    pub method: String,
    /// After `/api/v1/`: "linkedin-comments", "get-post/g1"; an upload's whole path,
    /// "/upload/m1".
    pub path: String,
    /// Its JSON body; `null` for none, or bytes (an upload's).
    pub body: Value,
    /// How many bytes its body held.
    pub bytes: usize,
}

/// A webhook registered with the stand-in: its id, where its events go, and the secret they are
/// signed with, which a test signs its events with as Publora would.
#[derive(Debug, Clone)]
pub struct Webhook {
    pub id: String,
    pub url: String,
    pub secret: String,
}

/// What the stand-in keeps while it serves: every request with its key, the post groups drafted
/// and the webhooks registered with each key, and the counter their ids are numbered by.
struct State {
    port: u16,
    sent: Mutex<Vec<(String, Sent)>>,
    groups: Mutex<Vec<(String, Value)>>,
    webhooks: Mutex<Vec<(String, Webhook)>>,
    counter: AtomicU64,
}

/// The stand-in, serving until the tests end.
pub struct Publora {
    state: Arc<State>,
}

impl Publora {
    /// Serves the stand-in on a free port.
    pub fn start() -> Publora {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
        let port = listener.local_addr().expect("its address").port();
        let state = Arc::new(State {
            port,
            sent: Mutex::new(Vec::new()),
            groups: Mutex::new(Vec::new()),
            webhooks: Mutex::new(Vec::new()),
            counter: AtomicU64::new(0),
        });
        let serving = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let serving = Arc::clone(&serving);
                thread::spawn(move || answer(stream, &serving));
            }
        });
        Publora { state }
    }

    /// Where the API sends to: `http://127.0.0.1:<port>/api/v1`, as Publora's own address ends.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/api/v1", self.state.port)
    }

    /// What was sent with `key`, in the order it came: the posts, media and engagements, without
    /// what the API asks whenever a key is saved, which no test of what was posted asked for: the
    /// webhook it registers (or deletes; src/events.rs), which [`Publora::webhooks_with`] shows,
    /// and the accounts it reads (src/socials.rs), which [`Publora::connections_read_with`]
    /// counts. Saving a key, then reacting: `["POST linkedin-reactions"]`, not `["POST webhooks",
    /// "GET platform-connections", …]`.
    pub fn sent_with(&self, key: &str) -> Vec<Sent> {
        self.state
            .sent
            .lock()
            .expect("the requests are readable")
            .iter()
            .filter(|(with, sent)| {
                with == key && !sent.path.starts_with("webhooks") && !is_connections_read(sent)
            })
            .map(|(_, sent)| sent.clone())
            .collect()
    }

    /// How many times `key`'s accounts were read (`GET platform-connections`): as the key was
    /// saved, and as the API read them again (the channels, a sync).
    pub fn connections_read_with(&self, key: &str) -> usize {
        self.state
            .sent
            .lock()
            .expect("the requests are readable")
            .iter()
            .filter(|(with, sent)| with == key && is_connections_read(sent))
            .count()
    }

    /// The webhooks registered with `key` and not deleted, in the order they came.
    pub fn webhooks_with(&self, key: &str) -> Vec<Webhook> {
        self.state
            .webhooks
            .lock()
            .expect("the webhooks are readable")
            .iter()
            .filter(|(with, _)| with == key)
            .map(|(_, webhook)| webhook.clone())
            .collect()
    }

    /// Marks the post group `id` drafted with `key` as gone out at `at` (as Publora writes a
    /// time: "2026-10-19T09:00:00.000Z"), so a test can read a period's posts as Insights does.
    pub fn publish_at(&self, key: &str, id: &str, at: &str) {
        let mut groups = self.state.groups.lock().expect("the groups are writable");
        if let Some((_, group)) = groups
            .iter_mut()
            .find(|(with, group)| with == key && group["postGroupId"] == id)
        {
            group["status"] = json!("published");
            group["scheduledTime"] = json!(at);
        }
    }

    /// Marks the post group `id` drafted with `key` as Publora would once it went out
    /// (`published`), so a test can see what can't be changed after.
    pub fn publish(&self, key: &str, id: &str) {
        let mut groups = self.state.groups.lock().expect("the groups are writable");
        if let Some((_, group)) = groups
            .iter_mut()
            .find(|(with, group)| with == key && group["postGroupId"] == id)
        {
            group["status"] = json!("published");
        }
    }
}

/// Reads one request from `stream`, keeps it with its key, and answers it.
fn answer(stream: TcpStream, state: &State) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // "POST /api/v1/linkedin-comments HTTP/1.1": its method, then its path after the API's
    // prefix (an upload's, outside the API, kept whole).
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let whole = words.next().unwrap_or_default();
    let path = whole.strip_prefix("/api/v1/").unwrap_or(whole).to_string();

    // Its headers: the key it came with, and how long its body is.
    let (mut key, mut length) = (String::new(), 0);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "x-publora-key" => key = value.trim().to_string(),
            "content-length" => length = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    let (status, answer) = reply(state, &method, &path, &key, &json);
    let sent = Sent {
        method,
        path,
        body: json,
        bytes: body.len(),
    };
    state
        .sent
        .lock()
        .expect("the requests are writable")
        .push((key, sent));
    let answer = answer.to_string();
    let response = format!(
        "HTTP/1.1 {status} Stand-in\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{answer}",
        answer.len()
    );
    let _ = (&stream).write_all(response.as_bytes());
}

/// Whether `sent` reads its key's accounts: `GET platform-connections`.
fn is_connections_read(sent: &Sent) -> bool {
    sent.method == "GET" && sent.path == "platform-connections"
}

/// The key that reaches Tom as well as Jane holds this: "sk_pub_agency_1".
const AGENCY: &str = "agency";

/// A key starting with this reads its accounts but is refused (401) everything else, as a key
/// Publora stops taking between two syncs: "lapsed-1", for a part to try the next key.
const LAPSED: &str = "lapsed-";

/// The accounts connected to `key`'s Publora, as `GET /platform-connections` answers: Jane on
/// LinkedIn and X, and one on a platform we don't publish to, for every key; Tom too for a key
/// holding [`AGENCY`], so two keys reach Jane, one account.
fn connections_for(key: &str) -> Value {
    let mut connections = vec![
        json!({ "platformId": "linkedin-jane", "displayName": "Jane Doe", "username": "jane",
                "profileImageUrl": null, "profileUrl": "https://linkedin.com/in/jane",
                "connectionStatus": "active" }),
        json!({ "platformId": "twitter-jane", "username": "jane" }),
        json!({ "platformId": "myspace-jane", "username": "jane" }),
    ];
    if key.contains(AGENCY) {
        connections.push(json!({
            "platformId": "linkedin-tom", "displayName": "Tom Reed", "username": "tom",
            "profileImageUrl": null, "profileUrl": "https://linkedin.com/in/tom",
            "connectionStatus": "reconnect_required",
        }));
    }
    json!({ "success": true, "connections": connections })
}

/// What Publora answers `method path` with `key` and `body`, as the table above says.
fn reply(state: &State, method: &str, path: &str, key: &str, body: &Value) -> (u16, Value) {
    // A key `refuse-<code>` is refused with that status; a 429 as Publora gives LinkedIn's limit,
    // asking to wait two hours. A suffix after the code tells a test's key apart from another's,
    // refused the same: "refuse-429-account" is a 429 too.
    if let Some(refusal) = key.strip_prefix("refuse-") {
        let code = refusal
            .split('-')
            .next()
            .and_then(|code| code.parse().ok())
            .unwrap_or(500);
        if code == 429 {
            return (
                429,
                json!({ "error": "LINKEDIN_RATE_LIMITED", "retryAfter": LIMITED_FOR }),
            );
        }
        return (code, json!({ "error": "refused by the stand-in" }));
    }
    // A lapsed key reads its accounts, and nothing else.
    if key.starts_with(LAPSED) && !(method == "GET" && path == "platform-connections") {
        return (401, json!({ "error": "refused by the stand-in" }));
    }
    // The path without its query, and the query's pairs: "list-posts?page=2" → "list-posts",
    // [("page", "2")].
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let asked = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
    };
    let parts: Vec<&str> = route.split('/').collect();
    match (method, parts.as_slice()) {
        ("GET", ["platform-connections"]) => (200, connections_for(key)),
        ("POST" | "DELETE", ["linkedin-reactions"]) => (200, json!({ "success": true })),
        ("POST", ["linkedin-reshare"]) => (
            200,
            json!({ "success": true, "reshare": { "id": "urn:li:share:9001" } }),
        ),
        ("POST", ["linkedin-comments"]) => {
            let post = body["postedId"].as_str().unwrap_or("urn:li:activity:0");
            (
                200,
                json!({ "success": true,
                        "comment": { "commentUrn": format!("urn:li:comment:({post},9002)") } }),
            )
        }
        ("POST", ["create-post"]) => create(state, key, body),
        ("GET", ["get-post", id]) => with_group(state, key, id, |group| (200, shown(group))),
        ("GET", ["list-posts"]) => list(
            state,
            key,
            asked("status"),
            (asked("page"), asked("limit")),
            (
                asked("sortBy").as_deref() == Some("scheduledTime"),
                asked("sortOrder").as_deref() == Some("desc"),
            ),
            (asked("fromDate"), asked("toDate")),
        ),
        ("PUT", ["update-post", id]) => with_group(state, key, id, |group| update(group, body)),
        ("DELETE", ["delete-post", id]) => delete(state, key, id),
        ("POST", ["get-upload-url"]) => upload_url(state, key, body),
        ("PUT", ["", "upload", _]) => (200, json!({})),
        ("POST", ["complete-media", media]) => with_medium(state, key, media, |medium| {
            medium["status"] = json!("ready");
            (200, json!({ "success": true, "status": "ready" }))
        }),
        ("DELETE", ["media", media]) => remove_medium(state, key, media),
        ("POST", ["webhooks"]) => create_webhook(state, key, body),
        ("DELETE", ["webhooks", id]) => delete_webhook(state, key, id),
        (
            "POST",
            [
                route @ ("linkedin-post-statistics"
                | "post-statistics"
                | "linkedin-account-statistics"
                | "linkedin-followers"
                | "profile-statistics"),
            ],
        ) => statistics(key, route, body),
        _ => (404, json!({ "error": "no such endpoint" })),
    }
}

/// Registers a webhook of `body` for `key` (201), numbered by the stand-in's counter: "w1", its
/// secret "secret-w1"; refused, as Publora refuses, without a URL.
fn create_webhook(state: &State, key: &str, body: &Value) -> (u16, Value) {
    let Some(url) = body["url"].as_str() else {
        return (
            400,
            json!({ "error": "Name, URL, and at least one event are required" }),
        );
    };
    let id = format!("w{}", state.counter.fetch_add(1, Ordering::SeqCst) + 1);
    let webhook = Webhook {
        id: id.clone(),
        url: url.to_string(),
        secret: format!("secret-{id}"),
    };
    let answer = json!({ "success": true, "webhook": { "_id": id, "name": body["name"],
                         "url": url, "events": body["events"], "secret": webhook.secret,
                         "isActive": true } });
    state
        .webhooks
        .lock()
        .expect("the webhooks are writable")
        .push((key.to_string(), webhook));
    (201, answer)
}

/// Deletes the key's webhook `id`; 404 for none.
fn delete_webhook(state: &State, key: &str, id: &str) -> (u16, Value) {
    let mut webhooks = state.webhooks.lock().expect("the webhooks are writable");
    let before = webhooks.len();
    webhooks.retain(|(with, webhook)| !(with == key && webhook.id == id));
    if webhooks.len() == before {
        return (404, json!({ "error": "Webhook not found" }));
    }
    (200, json!({ "success": true }))
}

/// Drafts a group of `body` for `key`, numbered by the stand-in's counter: "g1", "g2"…
fn create(state: &State, key: &str, body: &Value) -> (u16, Value) {
    let content = body["content"].as_str().unwrap_or_default();
    if content.trim().is_empty() {
        return (
            400,
            json!({ "error": "content is required", "code": "VALIDATION" }),
        );
    }
    let n = state.counter.fetch_add(1, Ordering::SeqCst) + 1;
    let id = format!("g{n}");
    // Its times, as Publora writes them, ordered by the counter so the latest is the last made.
    let at = format!("2026-03-01T14:00:{:02}.000Z", n % 60);
    let group = json!({
        "postGroupId": id,
        "status": "draft",
        "content": content,
        "platforms": body["platforms"],
        "firstComments": body.get("firstComments").cloned().unwrap_or(json!([])),
        "scheduledTime": null,
        "media": [],
        "createdAt": at,
        "updatedAt": at,
        "order": n,
    });
    state
        .groups
        .lock()
        .expect("the groups are writable")
        .push((key.to_string(), group));
    (
        200,
        json!({ "success": true, "postGroupId": id, "scheduledTime": null }),
    )
}

/// The group as get-post answers it: its parts, and one post per channel, as it stands, with
/// its id on the platform once published ([`posted_id`]).
fn shown(group: &Value) -> Value {
    let published = group["status"] == "published";
    let posts: Vec<Value> = group["platforms"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|platform| platform.as_str()?.split_once('-'))
        .map(|(platform, id)| {
            let posted = published.then(|| posted_id(platform, group));
            json!({ "platform": platform, "platformId": id, "content": group["content"],
                    "status": group["status"], "postedId": posted })
        })
        .collect();
    let mut answer = group.clone();
    answer["success"] = json!(true);
    answer["posts"] = json!(posts);
    answer
}

/// The id the platform gave the group's post once out, in its own form, numbered by the group:
///
/// | platform   | group `g7`'s posted id                  |
/// | ---------- | --------------------------------------- |
/// | `linkedin` | `urn:li:share:7007`                     |
/// | `twitter`  | `1790000000000000007`                   |
/// | `bluesky`  | `at://did:plc:jane/app.bsky.feed.post/g7` |
/// | `mastodon` | `117232239423110007`                    |
fn posted_id(platform: &str, group: &Value) -> String {
    let n = group["order"].as_u64().unwrap_or_default();
    let id = group["postGroupId"].as_str().unwrap_or_default();
    match platform {
        "linkedin" => format!("urn:li:share:{}", 7000 + n),
        "twitter" => format!("{}", 1_790_000_000_000_000_000_u64 + n),
        "bluesky" => format!("at://did:plc:jane/app.bsky.feed.post/{id}"),
        _ => format!("{}", 117_232_239_423_110_000_u64 + n),
    }
}

/// Publora's statistics, as the stand-in reports them for any post or channel of the key's: the
/// same figures each time, a key `starter-…` refused as a Starter plan is (403
/// `ANALYTICS_PLAN_REQUIRED`), and an account other than Jane's not found.
///
/// | request                          | answer                                                      |
/// | -------------------------------- | ----------------------------------------------------------- |
/// | linkedin-post-statistics         | IMPRESSION 1200, MEMBERS_REACHED 800, RESHARE 4, REACTION 36, COMMENT null |
/// | post-statistics                  | a Bluesky post: reactions 42, comments 3, reposts 7, quotes 1, saves 2; a Mastodon one: `null` |
/// | linkedin-account-statistics      | IMPRESSION 45230, MEMBERS_REACHED 22150, RESHARE 89, REACTION 1234, COMMENT 256 |
/// | linkedin-followers               | followersCount 1234                                         |
/// | profile-statistics               | followers 321                                               |
fn statistics(key: &str, route: &str, body: &Value) -> (u16, Value) {
    if key.starts_with("starter-") {
        return (
            403,
            json!({ "error": "Analytics require the Pro plan", "code": "ANALYTICS_PLAN_REQUIRED" }),
        );
    }
    let account = body["platformId"].as_str().unwrap_or_default();
    let janes = account.ends_with("-jane");
    match route {
        "linkedin-post-statistics" => (
            200,
            json!({ "success": false, "cached": false,
                    "metrics": { "IMPRESSION": 1200, "MEMBERS_REACHED": 800, "RESHARE": 4,
                                 "REACTION": 36, "COMMENT": null } }),
        ),
        "post-statistics" => {
            let stats: serde_json::Map<String, Value> = body["posts"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|post| {
                    let figures = (post["platform"] == "bluesky").then(|| {
                        json!({ "reactions": 42, "comments": 3, "reposts": 7, "quotes": 1,
                                "saves": 2, "impressions": null, "reach": null, "clicks": null })
                    });
                    let id = post["postedId"].as_str().unwrap_or_default().to_string();
                    (id, json!(figures))
                })
                .collect();
            (200, json!({ "success": true, "stats": stats }))
        }
        _ if !janes => (404, json!({ "error": "LinkedIn connection not found" })),
        "linkedin-account-statistics" => (
            200,
            json!({ "success": true, "aggregation": "TOTAL", "cached": false,
                    "metrics": { "IMPRESSION": 45230, "MEMBERS_REACHED": 22150, "RESHARE": 89,
                                 "REACTION": 1234, "COMMENT": 256 } }),
        ),
        "linkedin-followers" => (
            200,
            json!({ "success": true, "followersCount": 1234, "cached": false }),
        ),
        _ => (
            200,
            json!({ "success": true, "profile": { "followers": 321, "following": 12, "posts": 40 } }),
        ),
    }
}

/// The key's groups as list-posts answers: of `status` when asked, timed between `from` and `to`
/// when asked, the latest made first (or by their times, `by_time`: the soonest first, the latest
/// first when `sortOrder=desc`), a page of `limit` (20 when not asked) from the `page`th.
fn list(
    state: &State,
    key: &str,
    status: Option<String>,
    (page, limit): (Option<String>, Option<String>),
    (by_time, descending): (bool, bool),
    (from, to): (Option<String>, Option<String>),
) -> (u16, Value) {
    let page: usize = page.and_then(|page| page.parse().ok()).unwrap_or(1).max(1);
    let limit: usize = limit.and_then(|limit| limit.parse().ok()).unwrap_or(20);
    let groups = state.groups.lock().expect("the groups are readable");
    // Within `fromDate` and `toDate` when asked, both ends in, compared as written (ISO 8601 in
    // one form sorts as time does); a group with no time left out, as Publora leaves it.
    let within = |group: &Value| {
        if from.is_none() && to.is_none() {
            return true;
        }
        let Some(time) = group["scheduledTime"].as_str() else {
            return false;
        };
        from.as_deref().is_none_or(|from| time >= from) && to.as_deref().is_none_or(|to| time <= to)
    };
    let mut kept: Vec<&Value> = groups
        .iter()
        .filter(|(with, group)| {
            with == key
                && within(group)
                && status
                    .as_ref()
                    .is_none_or(|status| group["status"] == *status)
        })
        .map(|(_, group)| group)
        .collect();
    // By their times (ISO 8601 in one form, which sorts as text) when asked
    // (`sortBy=scheduledTime`), soonest first, or the latest first (`sortOrder=desc`); else the
    // latest made first.
    if by_time {
        kept.sort_by_key(|group| group["scheduledTime"].as_str().map(str::to_string));
        if descending {
            kept.reverse();
        }
    } else {
        kept.sort_by_key(|group| std::cmp::Reverse(group["order"].as_u64()));
    }
    let total = kept.len();
    let posts: Vec<Value> = kept
        .into_iter()
        .skip((page - 1) * limit)
        .take(limit)
        .map(|group| {
            let platforms: Vec<Value> = group["platforms"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|platform| json!({ "platformId": platform, "status": group["status"] }))
                .collect();
            let media: Vec<Value> = group["media"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|medium| medium["mediaId"].clone())
                .collect();
            json!({ "postGroupId": group["postGroupId"], "content": group["content"],
                    "status": group["status"], "scheduledTime": group["scheduledTime"],
                    "createdAt": group["createdAt"], "updatedAt": group["updatedAt"],
                    "platforms": platforms, "mediaUrls": media })
        })
        .collect();
    (
        200,
        json!({ "success": true, "posts": posts,
                "pagination": { "page": page, "limit": limit, "totalItems": total,
                                "hasNextPage": page * limit < total,
                                "hasPrevPage": page > 1 } }),
    )
}

/// The parts `body` gives replaced in `group`, and it sent as asked: `status` and
/// `scheduledTime` as given ("scheduled" at a time, "draft"), `publishNow` out at once
/// (`published`). Refused, as Publora refuses, for one published.
fn update(group: &mut Value, body: &Value) -> (u16, Value) {
    if group["status"] == "published" {
        return (
            400,
            json!({ "error": "Post is not editable", "code": "POST_NOT_EDITABLE" }),
        );
    }
    for part in [
        "content",
        "platforms",
        "firstComments",
        "status",
        "scheduledTime",
    ] {
        if let Some(given) = body.get(part) {
            group[part] = given.clone();
        }
    }
    if body["publishNow"] == true {
        group["status"] = json!("published");
    }
    (200, json!({ "success": true }))
}

/// Deletes the key's group `id`; 404 for none.
fn delete(state: &State, key: &str, id: &str) -> (u16, Value) {
    let mut groups = state.groups.lock().expect("the groups are writable");
    let before = groups.len();
    groups.retain(|(with, group)| !(with == key && group["postGroupId"] == id));
    if groups.len() == before {
        return (404, json!({ "error": "Post group not found" }));
    }
    (200, json!({ "success": true }))
}

/// A medium `m<n>` for the group `body` names, uploading, and where its bytes go: here.
fn upload_url(state: &State, key: &str, body: &Value) -> (u16, Value) {
    let id = body["postGroupId"].as_str().unwrap_or_default().to_string();
    let n = state.counter.fetch_add(1, Ordering::SeqCst) + 1;
    let media = format!("m{n}");
    let port = state.port;
    with_group(state, key, &id, |group| {
        let medium = json!({ "mediaId": media, "sourceFileName": body["fileName"],
                             "type": kind_of(body["contentType"].as_str().unwrap_or_default()),
                             "mimeType": body["contentType"], "status": "uploading" });
        if let Some(media) = group["media"].as_array_mut() {
            media.push(medium);
        }
        group["status"] = json!("draft");
        (
            200,
            json!({ "success": true, "mediaId": media,
                    "uploadUrl": format!("http://127.0.0.1:{port}/upload/{media}"),
                    "fileUrl": format!("https://media.example/{media}") }),
        )
    })
}

/// Publora's kind for a file of type `mime`.
fn kind_of(mime: &str) -> &'static str {
    if mime.starts_with("video/") {
        return "video";
    }
    if mime == "application/pdf" {
        return "document";
    }
    "image"
}

/// Takes the medium `media` off the key's group holding it; 404 for none.
fn remove_medium(state: &State, key: &str, media: &str) -> (u16, Value) {
    let mut groups = state.groups.lock().expect("the groups are writable");
    for (with, group) in groups.iter_mut() {
        let Some(list) = group["media"].as_array_mut() else {
            continue;
        };
        let before = list.len();
        list.retain(|medium| medium["mediaId"] != media);
        if with == key && list.len() < before {
            return (200, json!({ "success": true }));
        }
    }
    (404, json!({ "error": "Media not found" }))
}

/// `answer` for the key's group `id`, changed in place; 404 for none.
fn with_group(
    state: &State,
    key: &str,
    id: &str,
    answer: impl FnOnce(&mut Value) -> (u16, Value),
) -> (u16, Value) {
    let mut groups = state.groups.lock().expect("the groups are writable");
    match groups
        .iter_mut()
        .find(|(with, group)| with == key && group["postGroupId"] == id)
    {
        Some((_, group)) => answer(group),
        None => (404, json!({ "error": "Post group not found" })),
    }
}

/// `answer` for the key's medium `media`, changed in place; 404 for none.
fn with_medium(
    state: &State,
    key: &str,
    media: &str,
    answer: impl FnOnce(&mut Value) -> (u16, Value),
) -> (u16, Value) {
    let mut groups = state.groups.lock().expect("the groups are writable");
    let found = groups
        .iter_mut()
        .filter(|(with, _)| with == key)
        .filter_map(|(_, group)| group["media"].as_array_mut())
        .flat_map(|list| list.iter_mut())
        .find(|medium| medium["mediaId"] == media);
    match found {
        Some(medium) => answer(medium),
        None => (404, json!({ "error": "Media not found" })),
    }
}
