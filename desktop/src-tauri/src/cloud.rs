//! The app's client of our API (api/, docs/cloud.md): one method per route it uses, each sending
//! JSON and reading the answer into its type. The API is at this channel's `api_url`
//! (channel.rs): the deployed one for the installed app, `pnpm api dev`'s on this machine for the
//! dev build.
//!
//! A refusal (a 4xx, `{"error": "…"}`) becomes an [`Error`] with the API's own message, which
//! is written for the user ("The email or password is incorrect."); a 401 is
//! [`Refused::SignedOut`], so the account (account.rs) knows to forget its session. Nothing
//! here keeps state: the token is handed in by the account, which keeps it in the vault.
//!
//! Every call is recorded in the app's log (logs.rs, [`noted`]): the route, its status, its
//! answer's size and how long it took; for a refusal its message too, and for one that never got
//! an answer, its whole cause ("operation timed out"). A read asked again is two entries.

use std::time::{Duration, Instant};

use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use xsocial_core::imports::{Settings, Table};

use crate::channel;
use crate::inflight::ReadsInFlight;
use crate::logs::{self, Level};

/// How long a call may take before it fails: well over a sign-in's hashing, short enough that a
/// window waiting on it doesn't hang.
const TIMEOUT: Duration = Duration::from_secs(20);

/// How long a chunk of an import may take: it may carry megabytes of transcripts over a slow
/// connection.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(180);

/// How long a file's upload or download may take: up to 100 MB over a slow connection.
const FILE_TIMEOUT: Duration = Duration::from_secs(600);

/// A file as the API gave it ([`Cloud::file`]): whole (200), or the part asked (206, its
/// `Content-Range` saying which: "bytes 0-1023/48213").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub status: u16,
    pub mime: Option<String>,
    pub content_range: Option<String>,
    pub bytes: Vec<u8>,
}

/// The piece a file is sent in when its progress is reported: a 48 MB video is 192 pieces.
const UPLOAD_PIECE: usize = 256 * 1024;

/// A file to send to the API ([`Cloud::upload`]), reporting to `on_sent` if given.
pub struct FileUpload<'a> {
    pub method: Method,
    pub path: &'a str,
    pub mime: &'a str,
    pub bytes: Vec<u8>,
    pub on_sent: Option<OnSent>,
}

/// Told the bytes sent so far, after each piece.
pub type OnSent = Box<dyn FnMut(u64) + Send + Sync>;

/// `bytes` sent a piece at a time: 600 KB → 256, 256 and 88 KB, `on_sent` told 262,144, then
/// 524,288, then 614,400.
fn counted(bytes: Vec<u8>, mut on_sent: OnSent) -> reqwest::Body {
    let size = bytes.len();
    let pieces = (0..size).step_by(UPLOAD_PIECE).map(move |start| {
        let end = (start + UPLOAD_PIECE).min(size);
        on_sent(end as u64);
        Ok::<_, std::io::Error>(bytes[start..end].to_vec())
    });
    reqwest::Body::wrap_stream(futures_util::stream::iter(pieces))
}

/// The API.
pub struct Cloud {
    http: reqwest::Client,
    base: String,
    /// The reads on their way, shared by whoever asks the same at the same moment.
    reads_in_flight: ReadsInFlight<Result<(StatusCode, String), Refused>>,
}

/// One call to the API: `method path`, signed in with `token` if given, with `body` as JSON if
/// given, given up on after `timeout`.
struct Exchange<'a> {
    method: Method,
    path: &'a str,
    token: Option<&'a str>,
    body: Option<Value>,
    timeout: Duration,
}

/// Why a call failed. `Clone`, so one read's refusal reaches every caller sharing it
/// (inflight.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The session is no longer valid (401): signed out, its token forgotten.
    SignedOut(String),
    /// What was asked for isn't there (404), or isn't the user's to see, in words for the user.
    NotFound(String),
    /// What was asked for can't be done now (409): already done, or no longer possible.
    Conflict(String),
    /// Refused for what the API says (another 4xx), in words for the user.
    Said(String),
    /// The API couldn't be reached: no connection, or no answer in time.
    Unreachable(String),
    /// The API failed (a 5xx, or an answer it shouldn't give).
    Unavailable(String),
}

impl Refused {
    /// What to tell the user.
    pub fn message(&self) -> &str {
        match self {
            Refused::SignedOut(message)
            | Refused::NotFound(message)
            | Refused::Conflict(message)
            | Refused::Said(message)
            | Refused::Unreachable(message)
            | Refused::Unavailable(message) => message,
        }
    }
}

/// A new session: the token, given once, and who it signs in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub token: String,
    pub user: User,
    /// The org an org's invitation made them a member of, when they created their account
    /// with one.
    pub org_id: Option<String>,
}

/// An account, as the API shows it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub email: String,
    /// What the org sees them by: "Jane Doe"; their email's local part until they change it.
    pub name: String,
    /// When their picture was last set (`xsocial://localhost/pictures/<id>?v=<pictureAt>`);
    /// null when they have none, and their initials show.
    pub picture_at: Option<i64>,
}

/// What `PUT /v1/me` changes of the account, each field left out (`None`) kept.
#[derive(Debug, Default, Clone, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountChange {
    /// Their new name, trimmed, 1 to 100 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// One of the user's sessions: a device signed in.
#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    /// What the device called itself: "Xsocial on Jane's MacBook Pro".
    pub device: String,
    pub created_at: i64,
    pub used_at: i64,
    /// Whether it's this device's.
    pub current: bool,
}

/// What a member may do in an org: run it (`admin`) or work their own leads (`member`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Admin,
    Member,
}

/// An org the user belongs to, with their role in it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Org {
    pub id: String,
    pub name: String,
    pub role: Role,
}

/// A member of an org.
#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    pub email: String,
    /// What the org sees them by: "Jane Doe".
    pub name: String,
    /// When their picture was last set; null when their initials show.
    pub picture_at: Option<i64>,
    pub role: Role,
    /// When they joined.
    pub created_at: i64,
}

/// An invitation just made, with its code: the only time the code is ever seen.
#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub id: String,
    /// 5 digits: "04821".
    pub code: String,
    /// Whom it is for: only their account can use it.
    pub email: String,
    pub role: Role,
    pub expires_at: i64,
}

/// What an invitation's code is for, read before it is used: whom it is for, the org it joins
/// (`None` for an account invitation, whose holder creates their own org), and whether that
/// email has an account already (then its holder signs in to accept it).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invited {
    pub email: String,
    pub org: Option<OrgNamed>,
    pub role: Option<Role>,
    pub has_account: bool,
}

/// An org by name, as an invitation shows it before its holder is a member.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OrgNamed {
    pub id: String,
    pub name: String,
}

/// One of an org's open invitations, without its code.
#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: String,
    /// Whom it is for.
    pub email: String,
    pub role: Role,
    /// The email of the admin who made it.
    pub created_by: String,
    pub created_at: i64,
    pub expires_at: i64,
}

/// This device's import of its local data into an org (backup.rs), as the API keeps it: its id,
/// and how far each table got.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub id: String,
    pub tables: Vec<Progress>,
}

/// How far an import got with one local table: the last row sent, in the desktop's order, and
/// how many rows were sent.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub name: Table,
    pub last: String,
    pub sent: i64,
}

/// What came of a chunk of rows: how many the org had already (merged into its own), and those
/// not imported, with why.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Landing {
    pub merged: usize,
    pub skipped: Vec<Skipped>,
}

/// A local row not imported, and why: "not a LinkedIn profile: https://example.com/jane".
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Skipped {
    pub id: String,
    pub reason: String,
}

#[derive(Deserialize)]
struct Missing {
    missing: Vec<String>,
}

#[derive(Deserialize)]
struct Sessions {
    sessions: Vec<Session>,
}

#[derive(Deserialize)]
struct Orgs {
    orgs: Vec<Org>,
}

#[derive(Deserialize)]
struct Members {
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct Invitations {
    invitations: Vec<Invitation>,
}

/// A refusal's body.
#[derive(Deserialize)]
struct Refusal {
    error: String,
}

/// What a sign-in needs.
pub struct Credentials<'a> {
    pub email: &'a str,
    pub password: &'a str,
    /// What this device calls itself.
    pub device: &'a str,
}

/// How often the connection to the API is pinged (an HTTP/2 PING), idle or not, so it stays open
/// and one gone dead is found out.
const KEEP_WARM_EVERY: Duration = Duration::from_secs(10);

/// How long a ping may go unanswered before the connection counts as dead: closed, its calls
/// failed (each read then asked once more, on a new one: `retried`), the next made afresh.
const PING_ANSWERED_WITHIN: Duration = Duration::from_secs(5);

/// How long making a connection may take (DNS, TCP, TLS: 0.1 to 0.9 s from Cairo to Cloudflare's
/// edge, measured) before it is given up on, rather than the call's whole TIMEOUT.
const CONNECT_WITHIN: Duration = Duration::from_secs(5);

/// The client every call to the API goes through, its connection kept open between them: the API
/// answers over HTTP/2, so calls made at once share one connection, and a new one costs a TCP
/// and TLS handshake. reqwest drops a connection idle for 90 seconds; this one is never dropped
/// for idling, and is pinged every KEEP_WARM_EVERY, so the first click after a pause doesn't pay
/// the handshakes (a request then took 0.9 to 2.5 s, against 0.2 to 0.5 s on an open one).
///
/// All calls sharing it, a connection the network dropped without a word stalled every one of
/// them until it was found out: pinged every 30 s and answered within 20, calls waited 14 to 20 s
/// and failed ("http2 error: keep-alive timed out", 27 October). Now a dead one is found within
/// KEEP_WARM_EVERY + PING_ANSWERED_WITHIN, at most 15 s and usually less, and a new one that
/// can't be made fails after CONNECT_WITHIN. The plain client, should these settings ever not
/// build.
fn warm_client() -> reqwest::Client {
    reqwest::Client::builder()
        .pool_idle_timeout(None)
        .connect_timeout(CONNECT_WITHIN)
        .http2_keep_alive_interval(KEEP_WARM_EVERY)
        .http2_keep_alive_timeout(PING_ANSWERED_WITHIN)
        .http2_keep_alive_while_idle(true)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

impl Cloud {
    /// The API of this channel.
    pub fn new() -> Self {
        Self::at(channel::CURRENT.api_url())
    }

    /// The API at `base` ("http://127.0.0.1:8797"), for a test's own.
    pub fn at(base: &str) -> Self {
        Self {
            http: warm_client(),
            base: base.trim_end_matches('/').to_string(),
            reads_in_flight: ReadsInFlight::new(),
        }
    }

    /// The full address of the API's `path`: "/v1/health" → "https://api…/v1/health".
    pub fn url_of(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    // --- Accounts -------------------------------------------------------------------------------

    /// `POST /v1/invitations/lookup`: what the invitation `code` is for, before using it.
    pub async fn look_up_invitation(&self, code: &str) -> Result<Invited, Refused> {
        let body = json!({ "code": code });
        self.send(Method::POST, "/v1/invitations/lookup", None, Some(body))
            .await
    }

    /// `POST /v1/accounts`: creates the account the invitation `code` is made out to, with
    /// `password`, signed in on `device`.
    pub async fn create_account(
        &self,
        code: &str,
        password: &str,
        device: &str,
    ) -> Result<Started, Refused> {
        let body = json!({ "code": code, "password": password, "device": device });
        self.send(Method::POST, "/v1/accounts", None, Some(body))
            .await
    }

    /// `POST /v1/sessions`: signs in.
    pub async fn sign_in(&self, credentials: &Credentials<'_>) -> Result<Started, Refused> {
        let body = json!({
            "email": credentials.email,
            "password": credentials.password,
            "device": credentials.device,
        });
        self.send(Method::POST, "/v1/sessions", None, Some(body))
            .await
    }

    /// `DELETE /v1/sessions/current`: signs out.
    pub async fn sign_out(&self, token: &str) -> Result<(), Refused> {
        self.done(Method::DELETE, "/v1/sessions/current", token, None)
            .await
    }

    /// `GET /v1/me`: who is signed in.
    pub async fn me(&self, token: &str) -> Result<User, Refused> {
        self.send(Method::GET, "/v1/me", Some(token), None).await
    }

    /// `GET /v1/sessions`: the user's sessions.
    pub async fn sessions(&self, token: &str) -> Result<Vec<Session>, Refused> {
        let list: Sessions = self
            .send(Method::GET, "/v1/sessions", Some(token), None)
            .await?;
        Ok(list.sessions)
    }

    /// `DELETE /v1/sessions/<id>`: ends one of the user's sessions.
    pub async fn end_session(&self, token: &str, id: &str) -> Result<(), Refused> {
        let path = format!("/v1/sessions/{}", segment(id));
        self.done(Method::DELETE, &path, token, None).await
    }

    /// `PUT /v1/me/password`: changes the password, given the current one.
    pub async fn change_password(
        &self,
        token: &str,
        current: &str,
        password: &str,
    ) -> Result<(), Refused> {
        let body = json!({ "current": current, "password": password });
        self.done(Method::PUT, "/v1/me/password", token, Some(body))
            .await
    }

    /// `PUT /v1/me`: changes what `change` gives of the account (its name), and the account.
    pub async fn update_me(&self, token: &str, change: &AccountChange) -> Result<User, Refused> {
        let body = serde_json::to_value(change)
            .map_err(|error| unavailable(format!("the change couldn't be written: {error}")))?;
        self.send(Method::PUT, "/v1/me", Some(token), Some(body))
            .await
    }

    /// `PUT /v1/me/picture`: sets the account's picture to `jpeg` (pictures.rs, `square`), and
    /// the account, its `pictureAt` now.
    pub async fn set_picture(&self, token: &str, jpeg: Vec<u8>) -> Result<User, Refused> {
        let picture = FileUpload {
            method: Method::PUT,
            path: "/v1/me/picture",
            mime: "image/jpeg",
            bytes: jpeg,
            on_sent: None,
        };
        self.upload(token, picture).await
    }

    /// `GET /v1/orgs/<org>/members/<user>/picture`: a member's picture, its bytes and type.
    pub async fn member_picture(
        &self,
        token: &str,
        org: &str,
        user: &str,
    ) -> Result<Fetched, Refused> {
        let path = format!(
            "/v1/orgs/{}/members/{}/picture",
            segment(org),
            segment(user)
        );
        self.file(&path, token, None).await
    }

    // --- Orgs -----------------------------------------------------------------------------------

    /// `POST /v1/orgs`: creates an org, whose admin the user becomes.
    pub async fn create_org(&self, token: &str, name: &str) -> Result<Org, Refused> {
        let body = json!({ "name": name });
        self.send(Method::POST, "/v1/orgs", Some(token), Some(body))
            .await
    }

    /// `GET /v1/orgs`: the user's orgs.
    pub async fn orgs(&self, token: &str) -> Result<Vec<Org>, Refused> {
        let list: Orgs = self
            .send(Method::GET, "/v1/orgs", Some(token), None)
            .await?;
        Ok(list.orgs)
    }

    /// `POST /v1/invitations/accept`: joins an org with its `code`.
    pub async fn join_org(&self, token: &str, code: &str) -> Result<Org, Refused> {
        let body = json!({ "code": code });
        self.send(
            Method::POST,
            "/v1/invitations/accept",
            Some(token),
            Some(body),
        )
        .await
    }

    /// `GET /v1/orgs/<org>/members`.
    pub async fn members(&self, token: &str, org: &str) -> Result<Vec<Member>, Refused> {
        let path = format!("/v1/orgs/{}/members", segment(org));
        let list: Members = self.send(Method::GET, &path, Some(token), None).await?;
        Ok(list.members)
    }

    /// `PUT /v1/orgs/<org>/members/<user>`: gives a member a role.
    pub async fn set_role(
        &self,
        token: &str,
        org: &str,
        user: &str,
        role: Role,
    ) -> Result<(), Refused> {
        let path = format!("/v1/orgs/{}/members/{}", segment(org), segment(user));
        self.done(Method::PUT, &path, token, Some(json!({ "role": role })))
            .await
    }

    /// `DELETE /v1/orgs/<org>/members/<user>`: removes a member, or leaves.
    pub async fn remove_member(&self, token: &str, org: &str, user: &str) -> Result<(), Refused> {
        let path = format!("/v1/orgs/{}/members/{}", segment(org), segment(user));
        self.done(Method::DELETE, &path, token, None).await
    }

    /// `POST /v1/orgs/<org>/invitations`: makes an invitation for `email`, and its code.
    pub async fn invite(
        &self,
        token: &str,
        org: &str,
        email: &str,
        role: Role,
    ) -> Result<Made, Refused> {
        let path = format!("/v1/orgs/{}/invitations", segment(org));
        let body = json!({ "email": email, "role": role });
        self.send(Method::POST, &path, Some(token), Some(body))
            .await
    }

    /// `GET /v1/orgs/<org>/invitations`: its open invitations.
    pub async fn invitations(&self, token: &str, org: &str) -> Result<Vec<Invitation>, Refused> {
        let path = format!("/v1/orgs/{}/invitations", segment(org));
        let list: Invitations = self.send(Method::GET, &path, Some(token), None).await?;
        Ok(list.invitations)
    }

    /// `DELETE /v1/orgs/<org>/invitations/<id>`: takes one back.
    pub async fn revoke(&self, token: &str, org: &str, id: &str) -> Result<(), Refused> {
        let path = format!("/v1/orgs/{}/invitations/{}", segment(org), segment(id));
        self.done(Method::DELETE, &path, token, None).await
    }

    // --- Imports (backup.rs) --------------------------------------------------------------------

    /// `POST /v1/orgs/<org>/imports`: starts this device's import into `org`, or resumes the
    /// one started before.
    pub async fn start_import(
        &self,
        token: &str,
        org: &str,
        device: &str,
    ) -> Result<Import, Refused> {
        let path = format!("/v1/orgs/{}/imports", segment(org));
        let body = json!({ "device": device });
        self.send(Method::POST, &path, Some(token), Some(body))
            .await
    }

    /// `POST /v1/orgs/<org>/imports/<id>/rows`: sends a chunk of `table`'s rows, after which the
    /// table is up to `last`.
    pub async fn send_rows(
        &self,
        token: &str,
        org: &str,
        import: &str,
        table: Table,
        last: &str,
        rows: &[Value],
    ) -> Result<Landing, Refused> {
        let path = format!("/v1/orgs/{}/imports/{}/rows", segment(org), segment(import));
        let body = json!({ "table": table, "last": last, "rows": rows });
        let (status, text) = self
            .call(Exchange {
                method: Method::POST,
                path: &path,
                token: Some(token),
                body: Some(body),
                timeout: UPLOAD_TIMEOUT,
            })
            .await?;
        read(status, &text)
    }

    /// `POST /v1/orgs/<org>/imports/<id>/check`: which of `table`'s rows `ids` the org lacks.
    pub async fn missing_rows(
        &self,
        token: &str,
        org: &str,
        import: &str,
        table: Table,
        ids: &[String],
    ) -> Result<Vec<String>, Refused> {
        let path = format!(
            "/v1/orgs/{}/imports/{}/check",
            segment(org),
            segment(import)
        );
        let body = json!({ "table": table, "ids": ids });
        let missing: Missing = self
            .send(Method::POST, &path, Some(token), Some(body))
            .await?;
        Ok(missing.missing)
    }

    /// `PUT /v1/orgs/<org>/imports/<id>/settings`: fills what the org and the user have not set
    /// yet from the local `settings`.
    pub async fn import_settings(
        &self,
        token: &str,
        org: &str,
        import: &str,
        settings: &Settings,
    ) -> Result<(), Refused> {
        let path = format!(
            "/v1/orgs/{}/imports/{}/settings",
            segment(org),
            segment(import)
        );
        let body = serde_json::to_value(settings)
            .map_err(|error| unavailable(format!("the settings can't be sent ({error})")))?;
        let _: Value = self
            .send(Method::PUT, &path, Some(token), Some(body))
            .await?;
        Ok(())
    }

    /// `POST /v1/orgs/<org>/imports/<id>/finish`: every table is verified; the import is done.
    pub async fn finish_import(&self, token: &str, org: &str, import: &str) -> Result<(), Refused> {
        let path = format!(
            "/v1/orgs/{}/imports/{}/finish",
            segment(org),
            segment(import)
        );
        let _: Value = self
            .send(Method::POST, &path, Some(token), Some(json!({})))
            .await?;
        Ok(())
    }

    // --- Sending --------------------------------------------------------------------------------

    /// Calls `method path` signed in with `token`, with `body` as JSON if given, and reads the
    /// answer's JSON as `T`: what the org's routes (remote/) go through.
    pub async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> Result<T, Refused> {
        self.send(method, path, Some(token), body).await
    }

    /// Calls `method path` signed in with `token`, with `body` as JSON if given, for a route that
    /// answers JSON, or nothing (204) when it has nothing to give: `None` then.
    pub async fn json_or_nothing<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> Result<Option<T>, Refused> {
        let started = Instant::now();
        let (status, text) = self
            .call(Exchange {
                method: method.clone(),
                path,
                token: Some(token),
                body,
                timeout: TIMEOUT,
            })
            .await?;
        if status == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        misread(&method, path, started, read(status, &text)).map(Some)
    }

    /// Calls `method path` signed in with `token`, for a route that answers nothing (204).
    pub async fn empty(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> Result<(), Refused> {
        self.done(method, path, token, body).await
    }

    /// Sends `file` and reads the answer's JSON as `T`: an asset, a picture, a skill. Given up on
    /// after [`FILE_TIMEOUT`].
    pub async fn upload<T: DeserializeOwned>(
        &self,
        token: &str,
        file: FileUpload<'_>,
    ) -> Result<T, Refused> {
        let started = Instant::now();
        let (method, path) = (file.method.clone(), file.path);
        let answer = self.try_upload(token, file).await;
        let (status, text) = noted(&method, path, started, answer)?;
        misread(&method, path, started, read(status, &text))
    }

    /// [`Cloud::upload`]'s status and body, not yet noted nor read.
    async fn try_upload(
        &self,
        token: &str,
        file: FileUpload<'_>,
    ) -> Result<(StatusCode, String), Refused> {
        // Set by hand: a body sent in pieces has none, and the API refuses a file without it.
        let size = file.bytes.len();
        let body = match file.on_sent {
            None => reqwest::Body::from(file.bytes),
            Some(on_sent) => counted(file.bytes, on_sent),
        };
        let request = self
            .http
            .request(file.method, self.url_of(file.path))
            .timeout(FILE_TIMEOUT)
            .bearer_auth(token)
            .header(reqwest::header::CONTENT_TYPE, file.mime)
            .header(reqwest::header::CONTENT_LENGTH, size)
            .body(body);
        let response = request
            .send()
            .await
            .map_err(|error| unreachable(cause_of(error)))?;
        let status = response.status();
        let text = response.text().await.map_err(|error| {
            unavailable(format!(
                "the server's answer was cut short ({})",
                cause_of(error)
            ))
        })?;
        if status.is_client_error() || status.is_server_error() {
            return Err(refused(status, &text));
        }
        Ok((status, text))
    }

    /// Gets the file at `path`, signed in with `token`: whole, or only the bytes `range` asks
    /// (`"bytes=0-1023"`, as a video player asks), given up on after [`FILE_TIMEOUT`].
    pub async fn file(
        &self,
        path: &str,
        token: &str,
        range: Option<&str>,
    ) -> Result<Fetched, Refused> {
        let started = Instant::now();
        let answer = self.try_file(path, token, range).await;
        noted(&Method::GET, path, started, answer)
    }

    /// [`Cloud::file`], its refusal not yet noted.
    async fn try_file(
        &self,
        path: &str,
        token: &str,
        range: Option<&str>,
    ) -> Result<Fetched, Refused> {
        let mut request = self
            .http
            .get(self.url_of(path))
            .timeout(FILE_TIMEOUT)
            .bearer_auth(token);
        if let Some(range) = range {
            request = request.header(reqwest::header::RANGE, range);
        }
        let response = request
            .send()
            .await
            .map_err(|error| unreachable(cause_of(error)))?;
        let status = response.status();
        let header = |name: reqwest::header::HeaderName| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        let mime = header(reqwest::header::CONTENT_TYPE);
        let content_range = header(reqwest::header::CONTENT_RANGE);
        let bytes = response.bytes().await.map_err(|error| {
            unavailable(format!("the file was cut short ({})", cause_of(error)))
        })?;
        if status.is_client_error() || status.is_server_error() {
            return Err(refused(status, &String::from_utf8_lossy(&bytes)));
        }
        Ok(Fetched {
            status: status.as_u16(),
            mime,
            content_range,
            bytes: bytes.to_vec(),
        })
    }

    /// Calls `method path`, signed in with `token` if given, with `body` as JSON if given, and
    /// reads the answer's JSON as `T`.
    async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Result<T, Refused> {
        let started = Instant::now();
        let (status, text) = self
            .call(Exchange {
                method: method.clone(),
                path,
                token,
                body,
                timeout: TIMEOUT,
            })
            .await?;
        misread(&method, path, started, read(status, &text))
    }

    /// Calls a route that answers nothing (204) when done.
    async fn done(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> Result<(), Refused> {
        let (status, text) = self
            .call(Exchange {
                method,
                path,
                token: Some(token),
                body,
                timeout: TIMEOUT,
            })
            .await?;
        if status.is_success() {
            return Ok(());
        }
        Err(refused(status, &text))
    }

    /// Opens the WebSocket the API tells `org`'s desktops "changed" on (changes.rs), signed in
    /// with `token`: `GET /v1/orgs/<org>/changes`, upgraded, and the connection it upgraded.
    ///
    /// A WebSocket upgrades only from HTTP/1.1, so it goes through a client of its own that
    /// speaks nothing else, while the app's other calls may go over HTTP/2. reqwest makes the
    /// connection, so the socket is as secure, and goes through the same proxies, as every call;
    /// tokio-tungstenite only reads and writes its frames.
    pub async fn changes(&self, token: &str, org: &str) -> Result<reqwest::Upgraded, Refused> {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD;
        use reqwest::header::{CONNECTION, UPGRADE};

        let http = reqwest::Client::builder()
            .http1_only()
            .connect_timeout(TIMEOUT)
            .build()
            .map_err(|error| unavailable(format!("the connection can't be made ({error})")))?;
        // The handshake's key: 16 random bytes in base64, which the server answers with its own
        // proof it speaks WebSocket (RFC 6455, §4.1); a UUID v4's bytes are random enough.
        let key = STANDARD.encode(uuid::Uuid::new_v4().as_bytes());
        let request = http
            .get(format!("{}/v1/orgs/{}/changes", self.base, segment(org)))
            .bearer_auth(token)
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", key);
        // Only the handshake is timed: the connection it upgrades stays open as long as needed.
        let response = tokio::time::timeout(TIMEOUT, request.send())
            .await
            .map_err(|_| unreachable("it took too long"))?
            .map_err(unreachable)?;
        let status = response.status();
        if status != StatusCode::SWITCHING_PROTOCOLS {
            let text = response.text().await.unwrap_or_default();
            return Err(refused(status, &text));
        }
        response.upgrade().await.map_err(unreachable)
    }

    /// The status and body of an exchange; a refusal for a 4xx or 5xx. A read (`GET`) asked
    /// while the same one, by the same session, is on its way shares its answer (inflight.rs):
    /// one "changed" heard by the window, its panel and MCP asks the API once, not three times.
    async fn call(&self, exchange: Exchange<'_>) -> Result<(StatusCode, String), Refused> {
        if exchange.method != Method::GET {
            return self.call_with_retry(&exchange).await;
        }
        // Who asks is part of what is asked: another session's read may answer otherwise.
        let key = format!("{}\n{}", exchange.path, exchange.token.unwrap_or_default());
        self.reads_in_flight
            .read_or_join(key, self.call_with_retry(&exchange))
            .await
    }

    /// The status and body of an exchange, noted in the log with how long it took. A read the
    /// server never answered, or whose answer was cut short, is asked once more on a fresh try
    /// (`retried`): a connection that stalled for a moment (Cloudflare WARP on a lossy network)
    /// usually answers the second time.
    async fn call_with_retry(
        &self,
        exchange: &Exchange<'_>,
    ) -> Result<(StatusCode, String), Refused> {
        let (method, path) = (&exchange.method, exchange.path);
        let started = Instant::now();
        let first = noted(method, path, started, self.exchange_once(exchange).await);
        if !retried(method, &first) {
            return first;
        }
        let again = Instant::now();
        noted(method, path, again, self.exchange_once(exchange).await)
    }

    /// One try of an exchange, its refusal not yet noted.
    async fn exchange_once(
        &self,
        exchange: &Exchange<'_>,
    ) -> Result<(StatusCode, String), Refused> {
        let mut request = self
            .http
            .request(exchange.method.clone(), self.url_of(exchange.path))
            .timeout(exchange.timeout);
        if let Some(token) = exchange.token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = &exchange.body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|error| unreachable(cause_of(error)))?;
        let status = response.status();
        let text = response.text().await.map_err(|error| {
            unavailable(format!(
                "the server's answer was cut short ({})",
                cause_of(error)
            ))
        })?;
        if status.is_client_error() || status.is_server_error() {
            return Err(refused(status, &text));
        }
        Ok((status, text))
    }
}

/// A successful answer's body read as `T`; one that doesn't fit means the app and the API are
/// out of step.
fn read<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T, Refused> {
    serde_json::from_str(text).map_err(|_| {
        unavailable(format!(
            "the server answered {status} in an unexpected shape"
        ))
    })
}

/// A refusal's error, from its status and body: a 401 signs out; another 4xx says why, in the
/// API's words; a 5xx, or a body without its words, means the API is unavailable.
///
/// ```text
/// 401 {"error":"You're signed out. Sign in again."}  → SignedOut("You're signed out. …")
/// 404 {"error":"Not found."}                         → NotFound("Not found.")
/// 409 {"error":"You're already a member of this org."} → Conflict("You're already a member …")
/// 400 {"error":"Name the org in 1 to 100 …"}         → Said("Name the org in 1 to 100 …")
/// 500 {"error":"Something went wrong on our side."}    → Unavailable("Something went wrong …")
/// 502 <html>…                                        → Unavailable("Xsocial's server failed …")
/// ```
fn refused(status: StatusCode, text: &str) -> Refused {
    let message = serde_json::from_str::<Refusal>(text).map(|refusal| refusal.error);
    match (status, message) {
        (StatusCode::UNAUTHORIZED, Ok(message)) => Refused::SignedOut(message),
        (StatusCode::UNAUTHORIZED, Err(_)) => {
            Refused::SignedOut("You're signed out. Sign in again.".into())
        }
        (StatusCode::NOT_FOUND, Ok(message)) => Refused::NotFound(message),
        (StatusCode::CONFLICT, Ok(message)) => Refused::Conflict(message),
        (status, Ok(message)) if status.is_client_error() => Refused::Said(message),
        (_, Ok(message)) => Refused::Unavailable(message),
        (status, Err(_)) => unavailable(format!("Xsocial's server failed ({status}). Try again.")),
    }
}

fn unavailable(message: String) -> Refused {
    Refused::Unavailable(message)
}

/// Why `error` happened, every cause in turn (logs.rs, `cause`), without its URL, which the log
/// keeps as the route and a toast has no room for: "error decoding response body: operation
/// timed out", where the error alone says "error decoding response body for url (https://…)".
fn cause_of(error: reqwest::Error) -> String {
    logs::cause(&error.without_url())
}

/// Whether a call is asked once more after its first `answer`: a read (GET) the server couldn't
/// answer whole (not reached, cut short, a 5xx), which asks nothing twice of it. Never a write,
/// which might have gone through before its answer was lost: a draft saved twice, a run started
/// twice. Never a refusal the API meant (a 4xx), which says the same the second time.
///
/// | method | first answer          | asked again |
/// | ------ | --------------------- | ----------- |
/// | GET    | cut short, unreachable | yes        |
/// | GET    | 404, 409, 401         | no          |
/// | GET    | answered              | no          |
/// | POST   | cut short             | no          |
fn retried<T>(method: &Method, answer: &Result<T, Refused>) -> bool {
    *method == Method::GET
        && matches!(
            answer,
            Err(Refused::Unreachable(_) | Refused::Unavailable(_))
        )
}

/// What the API answered, as the log tells it: its status and its body's size.
trait Answer {
    fn status(&self) -> u16;
    fn size(&self) -> usize;
}

impl Answer for (StatusCode, String) {
    fn status(&self) -> u16 {
        self.0.as_u16()
    }

    fn size(&self) -> usize {
        self.1.len()
    }
}

impl Answer for Fetched {
    fn status(&self) -> u16 {
        self.status
    }

    fn size(&self) -> usize {
        self.bytes.len()
    }
}

/// Records `answer` in the app's log (logs.rs), with the route and how long it took since
/// `started`, and gives it back as it was: an answer as info, with its status and size; a
/// refusal ([`refusal`]) with its message.
///
/// ```text
/// GET /v1/orgs/c5fb…/tags, 57 ms, 200 →
/// {"level":"info","event":"api-answered","message":"GET /v1/orgs/c5fb…/tags 200",
///  "context":{"method":"GET","path":"/v1/orgs/c5fb…/tags","ms":57,"status":200,"bytes":1834}}
/// ```
fn noted<T: Answer>(
    method: &Method,
    path: &str,
    started: Instant,
    answer: Result<T, Refused>,
) -> Result<T, Refused> {
    match &answer {
        Ok(answered) => {
            let message = format!("{method} {path} {}", answered.status());
            let context = json!({
                "method": method.as_str(),
                "path": path,
                "ms": started.elapsed().as_millis(),
                "status": answered.status(),
                "bytes": answered.size(),
            });
            logs::record(Level::Info, "api-answered", &message, context);
        }
        Err(refused) => refusal(method, path, started, refused),
    }
    answer
}

/// Records `answer`'s refusal, if it is one, as [`refusal`]: an answer the app couldn't read
/// (out of step with the API), its exchange already noted as answered.
fn misread<T>(
    method: &Method,
    path: &str,
    started: Instant,
    answer: Result<T, Refused>,
) -> Result<T, Refused> {
    if let Err(refused) = &answer {
        refusal(method, path, started, refused);
    }
    answer
}

/// Records `refused` in the log, with the route and how long it took since `started`. How bad:
/// an unavailable API is an error, any other refusal a warning (the API said no), a sign-out the
/// least.
///
/// ```text
/// GET /v1/orgs/c5fb…/tags, 20,004 ms, cut short →
/// {"level":"error","event":"api-failed","message":"the server's answer was cut short (…)",
///  "context":{"method":"GET","path":"/v1/orgs/c5fb…/tags","ms":20004,"refused":"unavailable"}}
/// ```
fn refusal(method: &Method, path: &str, started: Instant, refused: &Refused) {
    let (level, kind) = match refused {
        Refused::Unavailable(_) => (Level::Error, "unavailable"),
        Refused::Unreachable(_) => (Level::Error, "unreachable"),
        Refused::Said(_) => (Level::Warn, "said"),
        Refused::NotFound(_) => (Level::Warn, "not-found"),
        Refused::Conflict(_) => (Level::Warn, "conflict"),
        Refused::SignedOut(_) => (Level::Info, "signed-out"),
    };
    let context = json!({
        "method": method.as_str(),
        "path": path,
        "ms": started.elapsed().as_millis(),
        "refused": kind,
    });
    logs::record(level, "api-failed", refused.message(), context);
}

/// The server could not be reached at all, for `error`: what went wrong first, then the cause
/// after a colon, as a toast shows them apart (its title, then the cause, quieter, below):
/// "Xsocial couldn't reach its server, check your connection: error sending request for url (…)".
fn unreachable(error: impl std::fmt::Display) -> Refused {
    Refused::Unreachable(format!(
        "Xsocial couldn't reach its server, check your connection: {error}"
    ))
}

/// An id as one segment of a path: anything but letters, digits, "-" and "_" escaped, so an id
/// can never reach another route ("a/b" → "a%2Fb"). Escapes a query's value as well.
pub fn segment(id: &str) -> String {
    id.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_out_on_a_401() {
        assert_eq!(
            refused(
                StatusCode::UNAUTHORIZED,
                r#"{"error":"You're signed out. Sign in again."}"#
            ),
            Refused::SignedOut("You're signed out. Sign in again.".into())
        );
        assert!(matches!(
            refused(StatusCode::UNAUTHORIZED, ""),
            Refused::SignedOut(_)
        ));
    }

    #[test]
    fn says_why_in_the_apis_words_for_a_4xx() {
        assert_eq!(
            refused(
                StatusCode::CONFLICT,
                r#"{"error":"You're already a member of this org."}"#
            ),
            Refused::Conflict("You're already a member of this org.".into())
        );
        assert_eq!(
            refused(StatusCode::NOT_FOUND, r#"{"error":"Not found."}"#),
            Refused::NotFound("Not found.".into())
        );
        assert_eq!(
            refused(StatusCode::BAD_REQUEST, r#"{"error":"Too long."}"#),
            Refused::Said("Too long.".into())
        );
    }

    #[test]
    fn is_unavailable_on_a_5xx_or_a_body_that_isnt_a_refusal() {
        assert!(matches!(
            refused(StatusCode::INTERNAL_SERVER_ERROR, r#"{"error":"Something went wrong."}"#),
            Refused::Unavailable(message) if message == "Something went wrong."
        ));
        assert!(matches!(
            refused(StatusCode::BAD_GATEWAY, "<html>"),
            Refused::Unavailable(message) if message.contains("502")
        ));
        assert!(matches!(
            refused(StatusCode::NOT_FOUND, "<html>"),
            Refused::Unavailable(_)
        ));
    }

    #[test]
    fn escapes_an_id_into_one_path_segment() {
        assert_eq!(segment("0d6b0e8e-6b5a"), "0d6b0e8e-6b5a");
        assert_eq!(segment("a/b?c"), "a%2Fb%3Fc");
        assert_eq!(segment(".."), "%2E%2E");
    }

    #[test]
    fn reads_the_apis_answers() {
        let org: Org = read(StatusCode::OK, r#"{"id":"o","name":"Acme","role":"admin"}"#).unwrap();

        assert_eq!(org.role, Role::Admin);
        assert!(read::<Org>(StatusCode::OK, r#"{"id":"o"}"#).is_err());
    }

    #[test]
    fn asks_a_read_once_more_when_it_was_cut_short_never_a_write() {
        let cut: Result<(), Refused> = Err(unavailable("cut short".into()));
        let missing: Result<(), Refused> = Err(Refused::NotFound("gone".into()));
        assert!(retried(&Method::GET, &cut));
        assert!(!retried(&Method::POST, &cut), "a write is never sent twice");
        assert!(!retried(&Method::PUT, &cut));
        assert!(!retried(&Method::GET, &missing), "the API meant it");
        assert!(!retried(&Method::GET, &Ok(())));
    }
}
