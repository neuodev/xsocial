//! Publora's API, as the publisher uses it: list the user's LinkedIn connections, and comment on
//! a post or reply to a comment as one of them. https://docs.publora.com
//!
//! Where a comment goes, the names of reactions, Publora's answers and its refusals in words are
//! shared with the API (packages/core, `publora`), where they are tested; only [`Publora`]
//! touches the network.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use xsocial_core::publora::{
    API, Connections, Created, KEY_HEADER, Reshared, reaction_type, refusal,
};

use crate::models::proposals::Reaction;

pub use xsocial_core::publora::{Connection, Target, target};

/// How long one request may take. A comment with no image is sent straight to LinkedIn.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A client for one Publora account.
pub struct Publora {
    http: reqwest::Client,
    key: String,
}

/// Why talking to Publora failed.
#[derive(Debug)]
pub enum Error {
    /// The request never got an answer: no network, DNS, TLS, a dropped connection.
    Network(reqwest::Error),
    /// Publora (or LinkedIn, through it) answered with an error status.
    Status { code: u16, body: String },
}

impl fmt::Display for Error {
    // The text a failed schedule records, so it should say what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "could not reach Publora: {error}"),
            Self::Status { code, body } => f.write_str(&refusal(*code, body)),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Network(error)
    }
}

impl Publora {
    pub fn new(key: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            key,
        }
    }

    /// The LinkedIn accounts connected to the Publora account; its other platforms (X,
    /// Instagram, …) are left out.
    pub async fn linkedin_connections(&self) -> Result<Vec<Connection>, Error> {
        let request = self.http.get(format!("{API}/platform-connections"));
        let answer: Connections = self.send(request).await?;
        Ok(answer.linkedin())
    }

    /// Publishes `message` at `target` as the LinkedIn connection `platform_id`, and returns
    /// the new comment's URN, "urn:li:comment:(urn:li:activity:7514…,7515…)".
    pub async fn comment(
        &self,
        platform_id: &str,
        target: &Target,
        message: &str,
    ) -> Result<String, Error> {
        let mut body = json!({
            "postedId": target.posted_id,
            "message": message,
            "platformId": platform_id,
        });
        if let Some(parent) = &target.parent_comment {
            body["parentComment"] = json!(parent);
        }
        let request = self
            .http
            .post(format!("{API}/linkedin-comments"))
            .json(&body);
        let created: Created = self.send(request).await?;
        Ok(created.comment.comment_urn)
    }

    /// Reacts to the post `posted_id` with `reaction` as the LinkedIn connection `platform_id`,
    /// in place of any reaction the account gave it. LinkedIn keeps one reaction per account and
    /// post, and refuses a second (409, `REACTION_ALREADY_EXISTS`), so the one there is taken
    /// back first, then the new one given.
    pub async fn react(
        &self,
        platform_id: &str,
        posted_id: &str,
        reaction: Reaction,
    ) -> Result<(), Error> {
        let body = json!({
            "postedId": posted_id,
            "platformId": platform_id,
            "reactionType": reaction_type(reaction),
        });
        let given = || {
            self.http
                .post(format!("{API}/linkedin-reactions"))
                .json(&body)
        };
        match self.send::<Value>(given()).await {
            Err(Error::Status { code: 409, .. }) => {
                self.unreact(platform_id, posted_id).await?;
                self.send::<Value>(given()).await.map(|_| ())
            }
            other => other.map(|_| ()),
        }
    }

    /// Takes back the reaction the connection `platform_id` gave the post `posted_id`.
    pub async fn unreact(&self, platform_id: &str, posted_id: &str) -> Result<(), Error> {
        let body = json!({ "postedId": posted_id, "platformId": platform_id });
        let request = self
            .http
            .delete(format!("{API}/linkedin-reactions"))
            .json(&body);
        self.send::<Value>(request).await.map(|_| ())
    }

    /// Reposts the post `parent` as the LinkedIn connection `platform_id`, with no text of its
    /// own, and returns the repost's URN. LinkedIn only reposts a "urn:li:share:…" or
    /// "urn:li:ugcPost:…"; an "urn:li:activity:…" is refused (400).
    pub async fn repost(&self, platform_id: &str, parent: &str) -> Result<String, Error> {
        let body = json!({ "platformId": platform_id, "parent": parent });
        let request = self
            .http
            .post(format!("{API}/linkedin-reshare"))
            .json(&body);
        let reshared: Reshared = self.send(request).await?;
        Ok(reshared.reshare.id)
    }

    // Sends a request with the account's key and reads a JSON answer, turning an error status
    // into `Error::Status` with Publora's explanation.
    async fn send<T: for<'de> Deserialize<'de>>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, Error> {
        let response = request
            .header(KEY_HEADER, &self.key)
            .timeout(TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status {
                code: status.as_u16(),
                body,
            });
        }
        Ok(response.json().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_failures_in_words_a_user_can_act_on() {
        let status = Error::Status {
            code: 401,
            body: String::new(),
        };

        assert_eq!(
            status.to_string(),
            "Publora rejected the API key (401): check it in Settings"
        );
    }
}
