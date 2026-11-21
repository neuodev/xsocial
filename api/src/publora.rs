//! Publora's API (https://docs.publora.com), as the API sends through it: list the org's channels
//! (and the LinkedIn ones engagements go out as), react, repost or comment as one of them, and
//! keep the org's publications (draft, read, list, change, delete, and put files into them).
//! The Worker's `fetch` does the HTTP; what is pure (targets, reaction names, answers and
//! refusals) is packages/core's (`publora`). The org's key is unsealed only here, never sent
//! anywhere but to Publora.
//!
//! Publora is at `PUBLORA_URL` (wrangler.jsonc's vars): its real address, and the tests' own
//! stand-in when they run (packages/testing/src/publora.rs). A client can also be the pretend
//! Publora of src/mock.rs, for an org developing with it ([`Publora::mock`]): then nothing is
//! sent anywhere.

use std::fmt;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use worker::{Data, Fetch, FixedLengthStream, Headers, Method, Request, RequestInit};
use xsocial_core::channels::{Channel, Platform};
use xsocial_core::engagements::Reaction;
use xsocial_core::metrics::{
    LinkedinFollowers, LinkedinStatistics, PlatformStatistics, ProfileStatistics,
};
use xsocial_core::publications::{
    CreatedPost, ListedPosts, PostGroup, UploadUrl, refusal as posts_refusal,
};
use xsocial_core::publora::{
    Connection, Connections, Created, KEY_HEADER, Reshared, Target, reaction_type, refusal,
    retry_after as publora_retry_after,
};

use crate::mock;

/// A client for one org's Publora account: the real one, or the pretend one.
pub struct Publora {
    backend: Backend,
}

enum Backend {
    /// Publora itself.
    Live(Live),
    /// The pretend Publora (src/mock.rs), numbering what it makes by `now`, the moment the
    /// client was made.
    Mock { now: i64 },
}

/// Publora's API at `url` ("https://api.publora.com/api/v1"), with the org's `key`.
struct Live {
    url: String,
    key: String,
}

/// Why talking to Publora failed.
#[derive(Debug)]
pub enum Error {
    /// The request never got an answer: no network, DNS, TLS, a dropped connection.
    Network(String),
    /// Publora (or LinkedIn, through it) answered with an error status: its code, its body, and
    /// its `Retry-After` header, if any, as it came.
    Status {
        code: u16,
        body: String,
        retry_after: Option<String>,
    },
}

impl fmt::Display for Error {
    /// The words a failed schedule records, saying what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "could not reach Publora: {error}"),
            Self::Status { code, body, .. } => f.write_str(&refusal(*code, body)),
        }
    }
}

impl From<worker::Error> for Error {
    fn from(error: worker::Error) -> Self {
        Self::Network(error.to_string())
    }
}

impl Error {
    /// The words for a refusal about a publication (drafting, changing, attaching), saying what
    /// to do (core's `publications::refusal`): not the engagements' words, which speak of
    /// LinkedIn connections and limits.
    pub fn for_posts(&self) -> String {
        match self {
            Self::Network(error) => format!("could not reach Publora: {error}"),
            Self::Status { code, body, .. } => posts_refusal(*code, body),
        }
    }

    /// How long LinkedIn asks the account to wait, when it limited it (429): in milliseconds,
    /// as its answer says (`xsocial_core::publora::retry_after`), `Some(None)` when it says not;
    /// `None` for any other error. `{"retryAfter":3600}` → `Some(Some(3_600_000))`.
    pub fn limited(&self) -> Option<Option<i64>> {
        match self {
            Self::Status {
                code: 429,
                body,
                retry_after,
            } => Some(publora_retry_after(body, retry_after.as_deref())),
            _ => None,
        }
    }

    /// Whether Publora answered that it has no such thing (404).
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Status { code: 404, .. })
    }

    /// Whether Publora refused because the org's plan has no analytics: a Starter key, answered
    /// 403 `ANALYTICS_PLAN_REQUIRED` for any statistics.
    pub fn is_plan_without_analytics(&self) -> bool {
        matches!(self, Self::Status { code: 403, body, .. } if body.contains("ANALYTICS_PLAN_REQUIRED"))
    }

    /// Whether Publora refused the org's key itself (401): nothing about one post, to say as
    /// such rather than as a post with no metrics.
    pub fn is_key_refused(&self) -> bool {
        matches!(self, Self::Status { code: 401, .. })
    }

    /// Whether it failed in passing, as a try later may not (docs/advocacy.md, stage 4): Publora
    /// unreachable, a timeout (408), or its own error (5xx); never a refusal of what was asked.
    ///
    /// | error                 | in passing |
    /// | --------------------- | ---------- |
    /// | network (no answer)   | yes        |
    /// | 408, 500, 502, 503    | yes        |
    /// | 400, 401, 403, 404    | no         |
    /// | 429 (LinkedIn's limit) | no: the pace's |
    pub fn is_passing(&self) -> bool {
        match self {
            Self::Network(_) => true,
            Self::Status { code, .. } => *code == 408 || (500..600).contains(code),
        }
    }
}

/// A publication to make in Publora, as `create-post` takes it: no time, so a draft.
pub struct NewPost<'a> {
    pub content: &'a str,
    pub platforms: &'a [String],
    pub first_comment: Option<&'a str>,
}

/// What to change of a publication in Publora, as `update-post` takes it: each part given
/// replaces what it had (`Some(None)` takes the first comment off), one left out keeps it; and
/// how to send it, if at all.
#[derive(Default)]
pub struct PostChange<'a> {
    pub content: Option<&'a str>,
    pub platforms: Option<&'a [String]>,
    pub first_comment: Option<Option<&'a str>>,
    pub sending: Option<Sending>,
}

/// How to send a publication, as `update-post` takes it:
///
/// | sending           | body                                                          |
/// | ----------------- | ------------------------------------------------------------- |
/// | `At(…)`           | `{ "status": "scheduled", "scheduledTime": "2026-03-01T14:00:00.000Z" }` |
/// | `Now`             | `{ "publishNow": true }`                                      |
/// | `Draft`           | `{ "status": "draft" }` (its time kept, as Publora keeps it)  |
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sending {
    /// Scheduled, or rescheduled, at this moment, as Publora writes one (core's `iso_of`):
    /// "2026-03-01T14:00:00.000Z".
    At(String),
    /// Out at once, at Publora's time.
    Now,
    /// Back to a draft, waiting for no time.
    Draft,
}

/// The moments a list keeps to, both ends in, as Publora writes them (core's `iso_of`): a
/// calendar's weeks, "2026-10-26T00:00:00.000Z" to "2026-11-02T00:00:00.000Z".
pub struct Span {
    pub from: String,
    pub to: String,
}

/// A webhook Publora registered: its id, and the secret each event it sends is signed with,
/// which Publora shows only as it registers it.
pub struct NewWebhook {
    pub id: String,
    pub secret: String,
}

/// What `POST /webhooks` answers (201): `{ "success": true, "webhook": { "_id": "65f8…",
/// "secret": "a1b2…", … } }`, read loosely.
#[derive(Deserialize)]
struct CreatedWebhook {
    webhook: WebhookCreated,
}

#[derive(Deserialize)]
struct WebhookCreated {
    #[serde(rename = "_id")]
    id: String,
    secret: String,
}

/// A file to put into a publication: its name, its type, and its bytes as a stream of a known
/// length, read from R2 as they are sent, so a 1 GB video never sits whole in the Worker's 128 MB.
pub struct Upload<'a> {
    pub name: &'a str,
    pub mime: &'a str,
    pub file: FixedLengthStream,
}

impl Publora {
    /// The org's Publora account, at `url`, with its `key`.
    pub fn new(url: &str, key: String) -> Self {
        let live = Live {
            url: url.trim_end_matches('/').to_string(),
            key,
        };
        Self {
            backend: Backend::Live(live),
        }
    }

    /// The pretend Publora, made at `now`.
    pub fn mock(now: i64) -> Self {
        Self {
            backend: Backend::Mock { now },
        }
    }

    /// The LinkedIn accounts connected to the org's Publora account.
    pub async fn linkedin_connections(&self) -> Result<Vec<Connection>, Error> {
        Ok(self.connections().await?.linkedin())
    }

    /// The org's channels: the accounts connected to its Publora account on every platform we
    /// publish to.
    pub async fn channels(&self) -> Result<Vec<Channel>, Error> {
        Ok(self.connections().await?.channels())
    }

    /// Every account connected, as `GET /platform-connections` answers.
    async fn connections(&self) -> Result<Connections, Error> {
        match &self.backend {
            Backend::Live(live) => live.send(Method::Get, "platform-connections", None).await,
            Backend::Mock { .. } => Ok(mock::connections()),
        }
    }

    /// Publishes `message` at `target` as the LinkedIn connection `platform_id`, and returns
    /// the new comment's URN, "urn:li:comment:(urn:li:activity:7514…,7515…)".
    pub async fn comment(
        &self,
        platform_id: &str,
        target: &Target,
        message: &str,
    ) -> Result<String, Error> {
        let live = match &self.backend {
            Backend::Live(live) => live,
            Backend::Mock { now } => return Ok(mock::comment(target, *now)),
        };
        let mut body = json!({
            "postedId": target.posted_id,
            "message": message,
            "platformId": platform_id,
        });
        if let Some(parent) = &target.parent_comment {
            body["parentComment"] = json!(parent);
        }
        let created: Created = live
            .send(Method::Post, "linkedin-comments", Some(&body))
            .await?;
        Ok(created.comment.comment_urn)
    }

    /// Reacts to the post `posted_id` with `reaction` as the LinkedIn connection `platform_id`,
    /// in place of any reaction the account gave it: LinkedIn refuses a second one (409), so the
    /// one there is taken back first, then the new one given.
    pub async fn react(
        &self,
        platform_id: &str,
        posted_id: &str,
        reaction: Reaction,
    ) -> Result<(), Error> {
        let live = match &self.backend {
            Backend::Live(live) => live,
            Backend::Mock { .. } => return Ok(()),
        };
        let body = json!({
            "postedId": posted_id,
            "platformId": platform_id,
            "reactionType": reaction_type(reaction),
        });
        let given = live
            .send::<Value>(Method::Post, "linkedin-reactions", Some(&body))
            .await;
        match given {
            Err(Error::Status { code: 409, .. }) => {
                let taken_back = json!({ "postedId": posted_id, "platformId": platform_id });
                live.send::<Value>(Method::Delete, "linkedin-reactions", Some(&taken_back))
                    .await?;
                live.send::<Value>(Method::Post, "linkedin-reactions", Some(&body))
                    .await
                    .map(|_| ())
            }
            other => other.map(|_| ()),
        }
    }

    /// Reposts the post `parent` as the LinkedIn connection `platform_id`, with no text of its
    /// own, and returns the repost's URN.
    pub async fn repost(&self, platform_id: &str, parent: &str) -> Result<String, Error> {
        let live = match &self.backend {
            Backend::Live(live) => live,
            Backend::Mock { now } => return Ok(mock::repost(*now)),
        };
        let body = json!({ "platformId": platform_id, "parent": parent });
        let reshared: Reshared = live
            .send(Method::Post, "linkedin-reshare", Some(&body))
            .await?;
        Ok(reshared.reshare.id)
    }

    // --- publications: the live Publora's alone; the pretend one's are kept in D1
    // (src/posts.rs, models/publications.rs) ------------------------------------------------

    /// The live Publora, for what only it keeps; refused for the pretend one, whose posts the
    /// API keeps itself (src/posts.rs never asks it).
    fn live(&self) -> Result<&Live, Error> {
        match &self.backend {
            Backend::Live(live) => Ok(live),
            Backend::Mock { .. } => Err(Error::Network(
                "the pretend Publora's posts are kept by the API".to_string(),
            )),
        }
    }

    /// Drafts `post` in Publora (`create-post` with no time); its post group's id.
    pub async fn create_post(&self, post: &NewPost<'_>) -> Result<String, Error> {
        let mut body = json!({ "content": post.content, "platforms": post.platforms });
        if let Some(first) = post.first_comment {
            body["firstComments"] = json!([{ "text": first }]);
        }
        let created: CreatedPost = self
            .live()?
            .send(Method::Post, "create-post", Some(&body))
            .await?;
        Ok(created.post_group_id)
    }

    /// The post group `id`, whole; `None` when Publora has none of that id.
    pub async fn get_post(&self, id: &str) -> Result<Option<PostGroup>, Error> {
        let found = self
            .live()?
            .send(Method::Get, &format!("get-post/{}", segment(id)), None)
            .await;
        match found {
            Err(error) if error.is_missing() => Ok(None),
            other => other.map(Some),
        }
    }

    /// A page of the org's post groups: `limit` from the `page`th (1 the first), of `status`
    /// (Publora's word) when given, timed within `span` when given; the scheduled soonest first,
    /// any other the latest made first.
    pub async fn list_posts(
        &self,
        status: Option<&str>,
        (page, limit): (u32, u32),
        span: Option<&Span>,
    ) -> Result<ListedPosts, Error> {
        // What is scheduled reads in the order it goes out; what went out, the latest out first;
        // any other list, the latest made first.
        let sort = match status {
            Some("scheduled") => "sortBy=scheduledTime&sortOrder=asc",
            Some("published" | "partially_published") => "sortBy=scheduledTime&sortOrder=desc",
            _ => "sortBy=createdAt&sortOrder=desc",
        };
        let mut path = format!("list-posts?page={page}&limit={limit}&{sort}");
        if let Some(status) = status {
            path.push_str(&format!("&status={status}"));
        }
        // Only those timed within the span, both ends in: "&fromDate=2026-10-26T00:00:00.000Z
        // &toDate=2026-11-02T00:00:00.000Z" (Publora leaves out what has no time).
        if let Some(span) = span {
            path.push_str(&format!("&fromDate={}&toDate={}", span.from, span.to));
        }
        self.live()?.send(Method::Get, &path, None).await
    }

    /// Changes the post group `id` as `change` says; nothing asked, nothing sent.
    pub async fn update_post(&self, id: &str, change: &PostChange<'_>) -> Result<(), Error> {
        let mut body = json!({});
        if let Some(content) = change.content {
            body["content"] = json!(content);
        }
        if let Some(platforms) = change.platforms {
            body["platforms"] = json!(platforms);
        }
        if let Some(first) = change.first_comment {
            body["firstComments"] = match first {
                Some(text) => json!([{ "text": text }]),
                None => json!([]),
            };
        }
        // How it goes out, in Publora's words.
        match &change.sending {
            Some(Sending::At(time)) => {
                body["status"] = json!("scheduled");
                body["scheduledTime"] = json!(time);
            }
            Some(Sending::Now) => body["publishNow"] = json!(true),
            Some(Sending::Draft) => body["status"] = json!("draft"),
            None => {}
        }
        if body.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(());
        }
        self.live()?
            .send::<Value>(
                Method::Put,
                &format!("update-post/{}", segment(id)),
                Some(&body),
            )
            .await
            .map(|_| ())
    }

    /// Deletes the post group `id`; false when Publora had none of that id.
    pub async fn delete_post(&self, id: &str) -> Result<bool, Error> {
        let deleted = self
            .live()?
            .send::<Value>(
                Method::Delete,
                &format!("delete-post/{}", segment(id)),
                None,
            )
            .await;
        match deleted {
            Err(error) if error.is_missing() => Ok(false),
            other => other.map(|_| true),
        }
    }

    /// Puts `upload` into the post group `id`, as Publora takes a file: a pre-signed address
    /// asked for it (`get-upload-url`), its bytes put there, then checked (`complete-media`);
    /// the medium's id. A scheduled group goes back to draft (Publora's rule).
    pub async fn upload(&self, id: &str, upload: Upload<'_>) -> Result<String, Error> {
        let live = self.live()?;
        let asked = json!({
            "fileName": upload.name,
            "contentType": upload.mime,
            "postGroupId": id,
        });
        let url: UploadUrl = live
            .send(Method::Post, "get-upload-url", Some(&asked))
            .await?;
        put_file(&url.upload_url, upload.mime, upload.file).await?;
        live.send::<Value>(
            Method::Post,
            &format!("complete-media/{}", segment(&url.media_id)),
            Some(&json!({})),
        )
        .await?;
        Ok(url.media_id)
    }

    /// Registers a webhook sending `events` to `url` (`POST /webhooks`); its id and signing
    /// secret, which Publora shows only now. Refused (400) for an address it won't call: a local
    /// one, in development.
    pub async fn create_webhook(&self, url: &str, events: &[&str]) -> Result<NewWebhook, Error> {
        let body = json!({ "name": "Xsocial", "url": url, "events": events });
        let created: CreatedWebhook = self
            .live()?
            .send(Method::Post, "webhooks", Some(&body))
            .await?;
        Ok(NewWebhook {
            id: created.webhook.id,
            secret: created.webhook.secret,
        })
    }

    /// Deletes the webhook `id`; false when Publora had none of that id (deleted on its app).
    pub async fn delete_webhook(&self, id: &str) -> Result<bool, Error> {
        let deleted = self
            .live()?
            .send::<Value>(Method::Delete, &format!("webhooks/{}", segment(id)), None)
            .await;
        match deleted {
            Err(error) if error.is_missing() => Ok(false),
            other => other.map(|_| true),
        }
    }

    /// How the LinkedIn post `posted_id` did, out on the channel `channel` (`POST
    /// /linkedin-post-statistics`, all five metrics): one post a call, cached by Publora 2 hours.
    pub async fn linkedin_post_statistics(
        &self,
        channel: &str,
        posted_id: &str,
    ) -> Result<LinkedinStatistics, Error> {
        let body = json!({ "platformId": channel, "postedId": posted_id, "queryTypes": "ALL" });
        self.live()?
            .send(Method::Post, "linkedin-post-statistics", Some(&body))
            .await
    }

    /// How Mastodon and Bluesky posts did (`POST /post-statistics`): each `(platform, channel,
    /// posted id)`, up to 50 a call (core's `PLATFORM_BATCH`), answered by posted id.
    pub async fn post_statistics(
        &self,
        posts: &[(Platform, &str, &str)],
    ) -> Result<PlatformStatistics, Error> {
        let posts: Vec<Value> = posts
            .iter()
            .map(|(platform, channel, posted_id)| {
                json!({ "platform": platform.as_str(), "platformId": channel, "postedId": posted_id })
            })
            .collect();
        self.live()?
            .send(
                Method::Post,
                "post-statistics",
                Some(&json!({ "posts": posts })),
            )
            .await
    }

    /// How all of the LinkedIn channel `channel`'s posts did together, over its life (`POST
    /// /linkedin-account-statistics`, all five metrics as a `TOTAL`).
    pub async fn linkedin_account_statistics(
        &self,
        channel: &str,
    ) -> Result<LinkedinStatistics, Error> {
        let body = json!({ "platformId": channel, "queryTypes": "ALL", "aggregation": "TOTAL" });
        self.live()?
            .send(Method::Post, "linkedin-account-statistics", Some(&body))
            .await
    }

    /// How many follow the LinkedIn channel `channel` (`POST /linkedin-followers`, its lifetime).
    pub async fn linkedin_followers(&self, channel: &str) -> Result<LinkedinFollowers, Error> {
        let body = json!({ "platformId": channel, "period": "lifetime" });
        self.live()?
            .send(Method::Post, "linkedin-followers", Some(&body))
            .await
    }

    /// How many follow the Mastodon or Bluesky channel `channel` (`POST /profile-statistics`).
    pub async fn profile_statistics(
        &self,
        platform: Platform,
        channel: &str,
    ) -> Result<ProfileStatistics, Error> {
        let body = json!({ "platform": platform.as_str(), "platformId": channel });
        self.live()?
            .send(Method::Post, "profile-statistics", Some(&body))
            .await
    }

    /// Takes the medium `media_id` off its post group; false when Publora had none of that id.
    pub async fn remove_medium(&self, media_id: &str) -> Result<bool, Error> {
        let removed = self
            .live()?
            .send::<Value>(
                Method::Delete,
                &format!("media/{}", segment(media_id)),
                None,
            )
            .await;
        match removed {
            Err(error) if error.is_missing() => Ok(false),
            other => other.map(|_| true),
        }
    }
}

/// An id as one part of a path, its characters other than letters, digits, `-` and `_` escaped:
/// Publora's ids are hex ("507f1f77bcf86cd799439011"), so this only guards against one that
/// isn't ("a/b" → "a%2Fb").
fn segment(id: &str) -> String {
    id.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Puts `file`, of type `mime`, at a pre-signed `url` (Publora's storage) as a request's whole
/// body, streamed: its known length sent as `Content-Length`, which storage asks for a PUT. An
/// error status is refused as Publora's are.
async fn put_file(url: &str, mime: &str, file: FixedLengthStream) -> Result<(), Error> {
    let headers = Headers::new();
    headers.set("Content-Type", mime)?;
    let body = JsValue::from(Data::Stream(file));
    let mut init = RequestInit::new();
    init.with_method(Method::Put)
        .with_headers(headers)
        .with_body(Some(body));
    let request = Request::new_with_init(url, &init)?;
    let response = Fetch::Request(request).send().await?;
    refused(response).await.map(|_| ())
}

/// `response`, when its status is a success (2xx); else what it refused with, as
/// `Error::Status`: its code, its body as text, and its `Retry-After` header.
async fn refused(mut response: worker::Response) -> Result<worker::Response, Error> {
    let code = response.status_code();
    if (200..300).contains(&code) {
        return Ok(response);
    }
    let retry_after = response.headers().get("Retry-After").ok().flatten();
    let body = response.text().await.unwrap_or_default();
    Err(Error::Status {
        code,
        body,
        retry_after,
    })
}

impl Live {
    /// Sends `method` to `path` of the API with the account's key, `body` as JSON if given, and
    /// reads a JSON answer, turning an error status into `Error::Status`.
    async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<T, Error> {
        let headers = Headers::new();
        headers.set(KEY_HEADER, &self.key)?;
        if body.is_some() {
            headers.set("Content-Type", "application/json")?;
        }
        let mut init = RequestInit::new();
        init.with_method(method)
            .with_headers(headers)
            .with_body(body.map(|body| JsValue::from_str(&body.to_string())));
        let request = Request::new_with_init(&format!("{}/{path}", self.url), &init)?;
        let response = Fetch::Request(request).send().await?;
        let mut answered = refused(response).await?;
        Ok(answered.json().await?)
    }
}
