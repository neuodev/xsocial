//! Publora's API (https://docs.publora.com), as the API sends through it: list the org's channels
//! (and the LinkedIn ones engagements go out as), and react, repost or comment as one of them.
//! The Worker's `fetch` does the HTTP; what is pure (targets, reaction names, answers and
//! refusals) is packages/core's (`publora`). The org's key is unsealed only here, never sent
//! anywhere but to Publora.
//!
//! Publora is at `PUBLORA_URL` (wrangler.jsonc's vars): its real address, and the tests' own
//! stand-in when they run (packages/testing/src/publora.rs). A client can also be the pretend
//! Publora of src/mock.rs, for an org developing with it ([`Publora::mock`]): then nothing is
//! sent anywhere.

use std::fmt;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use worker::{Fetch, Headers, Method, Request, RequestInit};
use xsocial_core::channels::Channel;
use xsocial_core::proposals::Reaction;
use xsocial_core::publora::{
    Connection, Connections, Created, KEY_HEADER, Reshared, Target, reaction_type, refusal,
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
    /// Publora (or LinkedIn, through it) answered with an error status.
    Status { code: u16, body: String },
}

impl fmt::Display for Error {
    /// The words a failed schedule records, saying what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "could not reach Publora: {error}"),
            Self::Status { code, body } => f.write_str(&refusal(*code, body)),
        }
    }
}

impl From<worker::Error> for Error {
    fn from(error: worker::Error) -> Self {
        Self::Network(error.to_string())
    }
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
        let mut response = Fetch::Request(request).send().await?;
        let code = response.status_code();
        if !(200..300).contains(&code) {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status { code, body });
        }
        Ok(response.json().await?)
    }
}
