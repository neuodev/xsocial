//! Publora's API, as the publisher uses it: list the user's LinkedIn connections, and comment on
//! a post or reply to a comment as one of them. https://docs.publora.com
//!
//! Where a comment goes is worked out from what Apify collected ([`target`]), a pure rule
//! tested on real items; only [`Publora`] touches the network.

use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::models::activities::Kind;
use crate::models::proposals::Reaction;

const API: &str = "https://api.publora.com/api/v1";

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
    // The text a failed proposal records, so it should say what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "could not reach Publora: {error}"),
            Self::Status { code: 401, .. } => {
                write!(
                    f,
                    "Publora rejected the API key (401): check it in Settings"
                )
            }
            Self::Status { code: 403, body } => write!(
                f,
                "Publora or LinkedIn refused (403), is API access on for your Publora plan? {}",
                excerpt(body)
            ),
            Self::Status { code: 404, .. } => write!(
                f,
                "Publora no longer has that LinkedIn connection (404): choose it again in Settings"
            ),
            Self::Status { code: 429, .. } => {
                write!(
                    f,
                    "LinkedIn is limiting this account's comments, likes and reposts for now (429): retry later"
                )
            }
            Self::Status { code, body } => write!(f, "Publora answered {code}: {}", excerpt(body)),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Network(error)
    }
}

// The start of an error body, enough to recognise it without filling the proposal's row.
fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
}

/// A LinkedIn account connected to Publora, to choose which one comments.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// Its id in Publora, "linkedin-Tz9W5i6ZYG": what comments are published with.
    pub platform_id: String,
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub profile_image_url: Option<String>,
    pub profile_url: Option<String>,
    /// `active`, or `reconnect_required` when the user must reconnect it on app.publora.com.
    /// Publora's own value, passed on as is.
    pub connection_status: Option<String>,
}

#[derive(Deserialize)]
struct Connections {
    connections: Vec<Connection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    comment: CreatedComment,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedComment {
    comment_urn: String,
}

/// A reaction as Publora (and LinkedIn's API) names it, which differs from the name LinkedIn
/// shows for four of the six:
///
/// | LinkedIn shows | API           |
/// | -------------- | ------------- |
/// | Like           | LIKE          |
/// | Celebrate      | PRAISE        |
/// | Support        | APPRECIATION  |
/// | Love           | EMPATHY       |
/// | Insightful     | INTEREST      |
/// | Funny          | ENTERTAINMENT |
pub fn reaction_type(reaction: Reaction) -> &'static str {
    match reaction {
        Reaction::Like => "LIKE",
        Reaction::Celebrate => "PRAISE",
        Reaction::Support => "APPRECIATION",
        Reaction::Love => "EMPATHY",
        Reaction::Insightful => "INTEREST",
        Reaction::Funny => "ENTERTAINMENT",
    }
}

// A repost's answer: `{ "reshare": { "id": "urn:li:share:…" } }`. Not strict: only the id is
// read, and Publora may add fields.
#[derive(Deserialize)]
struct Reshared {
    reshare: Reshare,
}

#[derive(Deserialize)]
struct Reshare {
    id: String,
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
        Ok(answer
            .connections
            .into_iter()
            .filter(|connection| connection.platform_id.starts_with("linkedin-"))
            .collect())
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
            .header("x-publora-key", &self.key)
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

/// Where a comment goes on LinkedIn: the post it is on, and for a reply, the comment it
/// answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The post's URN: "urn:li:share:…", "urn:li:activity:…" or "urn:li:ugcPost:…".
    pub posted_id: String,
    /// The comment replied to, "urn:li:comment:(urn:li:activity:…,…)"; `None` for a comment
    /// on the post itself.
    pub parent_comment: Option<String>,
}

/// Where to answer an activity, from its URL and the Apify item it came from; `None` when
/// neither says (a reaction, or an item in a shape we do not know).
///
/// A post is commented on through its `shareUrn`. For a repost that is the original post,
/// which is where LinkedIn shows a repost's comments too. An item without one falls back to
/// its activity id.
///
/// A comment is answered in its thread, which its URL names in `commentUrn`. LinkedIn threads
/// are one level deep, so when the lead's comment is itself a reply, `commentUrn` is the
/// comment at the top of the thread, and the answer goes under it, next to the lead's reply.
///
/// | kind    | from                                                      | posted id                 | parent comment                             |
/// | ------- | --------------------------------------------------------- | ------------------------- | ------------------------------------------ |
/// | post    | `"shareUrn": "urn:li:share:7514376742975836163"`          | `urn:li:share:7514376742975836163` | none                              |
/// | post    | no `shareUrn`, `"id": "7514376744083030019"`              | `urn:li:activity:7514376744083030019` | none                           |
/// | comment | `?commentUrn=urn:li:comment:(activity:751437…,751442…)`   | `urn:li:activity:751437…` | `urn:li:comment:(urn:li:activity:751437…,751442…)` |
/// | comment | `?commentUrn=urn:li:comment:(ugcPost:751336…,751347…)`    | `urn:li:ugcPost:751336…`  | `urn:li:comment:(urn:li:ugcPost:751336…,751347…)`  |
/// | comment | a URL without `commentUrn`                                | none                      |                                            |
pub fn target(kind: Kind, url: &str, raw: &Value) -> Option<Target> {
    match kind {
        Kind::Post => post_target(raw),
        Kind::Comment => comment_target(url),
        Kind::Reaction => None,
    }
}

fn post_target(raw: &Value) -> Option<Target> {
    let share = raw["shareUrn"]
        .as_str()
        .filter(|urn| urn.starts_with("urn:li:share:"));
    let posted_id = match share {
        Some(urn) => urn.to_string(),
        None => format!("urn:li:activity:{}", digits(raw["id"].as_str()?)?),
    };
    Some(Target {
        posted_id,
        parent_comment: None,
    })
}

fn comment_target(url: &str) -> Option<Target> {
    let url = Url::parse(url).ok()?;
    let (_, comment_urn) = url.query_pairs().find(|(name, _)| name == "commentUrn")?;
    // "urn:li:comment:(activity:7514376744083030019,7514421465161592834)"
    let inside = comment_urn
        .strip_prefix("urn:li:comment:(")?
        .strip_suffix(')')?;
    let (thread, comment) = inside.split_once(',')?;
    // LinkedIn's URLs shorten the post's URN ("activity:…"); Publora wants it in full.
    let thread = thread.strip_prefix("urn:li:").unwrap_or(thread);
    let (thread_kind, thread_id) = thread.split_once(':')?;
    if !matches!(thread_kind, "activity" | "ugcPost" | "share") {
        return None;
    }
    let post = format!("urn:li:{thread_kind}:{}", digits(thread_id)?);
    Some(Target {
        parent_comment: Some(format!("urn:li:comment:({post},{})", digits(comment)?)),
        posted_id: post,
    })
}

// `text` when it is a LinkedIn id, all digits; `None` otherwise.
fn digits(text: &str) -> Option<&str> {
    let all_digits = !text.is_empty() && text.chars().all(|char| char.is_ascii_digit());
    all_digits.then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    // URLs and items as Apify returned them for real activities.
    const REPLY_URL: &str = "https://www.linkedin.com/feed/update/urn:li:activity:7514376744083030019?commentUrn=urn%3Ali%3Acomment%3A%28activity%3A7514376744083030019%2C7514421465161592834%29&replyUrn=urn%3Ali%3Acomment%3A%28activity%3A7514376744083030019%2C7514436515951865856%29&dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287514421465161592834%2Curn%3Ali%3Aactivity%3A7514376744083030019%29";
    const UGC_COMMENT_URL: &str = "https://www.linkedin.com/feed/update/urn:li:ugcPost:7513366118279950336?commentUrn=urn%3Ali%3Acomment%3A%28ugcPost%3A7513366118279950336%2C7513476186405101568%29&dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287513476186405101568%2Curn%3Ali%3AugcPost%3A7513366118279950336%29";

    fn comment(posted_id: &str, parent: &str) -> Option<Target> {
        Some(Target {
            posted_id: posted_id.to_string(),
            parent_comment: Some(parent.to_string()),
        })
    }

    #[test]
    fn comments_on_a_post_through_its_share() {
        let raw =
            json!({"id": "7514376744083030019", "shareUrn": "urn:li:share:7514376742975836163"});

        assert_eq!(
            target(Kind::Post, "https://www.linkedin.com/posts/x", &raw),
            Some(Target {
                posted_id: "urn:li:share:7514376742975836163".to_string(),
                parent_comment: None,
            })
        );
    }

    #[test]
    fn falls_back_to_the_posts_activity_without_a_share() {
        let raw = json!({"id": "7514376744083030019"});

        assert_eq!(
            target(Kind::Post, "https://www.linkedin.com/posts/x", &raw).map(|t| t.posted_id),
            Some("urn:li:activity:7514376744083030019".to_string())
        );
        assert_eq!(target(Kind::Post, "", &json!({"id": "abc"})), None);
        assert_eq!(target(Kind::Post, "", &json!({})), None);
    }

    #[test]
    fn replies_in_the_thread_of_a_comment_even_when_it_is_a_reply() {
        assert_eq!(
            target(Kind::Comment, REPLY_URL, &json!({})),
            comment(
                "urn:li:activity:7514376744083030019",
                "urn:li:comment:(urn:li:activity:7514376744083030019,7514421465161592834)"
            )
        );
    }

    #[test]
    fn replies_to_a_comment_on_a_ugc_post() {
        assert_eq!(
            target(Kind::Comment, UGC_COMMENT_URL, &json!({})),
            comment(
                "urn:li:ugcPost:7513366118279950336",
                "urn:li:comment:(urn:li:ugcPost:7513366118279950336,7513476186405101568)"
            )
        );
    }

    #[test]
    fn accepts_a_comment_urn_written_in_full() {
        let url = "https://www.linkedin.com/feed/update/x?commentUrn=urn%3Ali%3Acomment%3A%28urn%3Ali%3Aactivity%3A1%2C2%29";

        assert_eq!(
            target(Kind::Comment, url, &json!({})),
            comment("urn:li:activity:1", "urn:li:comment:(urn:li:activity:1,2)")
        );
    }

    #[test]
    fn has_no_target_it_cannot_read() {
        let no_thread = "https://www.linkedin.com/feed/update/urn:li:activity:1";
        let odd_kind = "https://www.linkedin.com/feed/update/x?commentUrn=urn%3Ali%3Acomment%3A%28group%3A1%2C2%29";
        let not_ids = "https://www.linkedin.com/feed/update/x?commentUrn=urn%3Ali%3Acomment%3A%28activity%3Aa%2Cb%29";

        for url in [no_thread, odd_kind, not_ids, "not a url"] {
            assert_eq!(target(Kind::Comment, url, &json!({})), None, "{url}");
        }
        assert_eq!(target(Kind::Reaction, REPLY_URL, &json!({})), None);
    }

    #[test]
    fn reads_linkedin_connections_and_a_created_comment() {
        let connections: Connections = serde_json::from_str(
            r#"{"success":true,"connections":[{"platformId":"linkedin-Tz9W5i6ZYG",
            "username":"John Doe","displayName":"John Doe","profileImageUrl":null,
            "profileUrl":"https://linkedin.com/in/johndoe","tokenStatus":"valid",
            "connectionStatus":"active","lastError":null}]}"#,
        )
        .unwrap();
        let created: Created = serde_json::from_str(
            r#"{"success":true,"comment":{"id":"7516","commentUrn":"urn:li:comment:(urn:li:activity:1,7516)",
            "message":"Agreed","created":{"time":1791581276882}}}"#,
        )
        .unwrap();

        assert_eq!(
            connections
                .connections
                .first()
                .map(|c| c.platform_id.as_str()),
            Some("linkedin-Tz9W5i6ZYG")
        );
        assert_eq!(
            created.comment.comment_urn,
            "urn:li:comment:(urn:li:activity:1,7516)"
        );
    }

    // The names docs.publora.com/endpoints/linkedin-reactions accepts.
    #[test]
    fn names_each_reaction_as_the_api_does() {
        let all = [
            Reaction::Like,
            Reaction::Celebrate,
            Reaction::Support,
            Reaction::Love,
            Reaction::Insightful,
            Reaction::Funny,
        ];

        assert_eq!(
            all.map(reaction_type),
            [
                "LIKE",
                "PRAISE",
                "APPRECIATION",
                "EMPATHY",
                "INTEREST",
                "ENTERTAINMENT"
            ]
        );
    }

    // As docs.publora.com/endpoints/linkedin-reshare shows it.
    #[test]
    fn reads_a_reposts_urn() {
        let reshared: Reshared = serde_json::from_str(
            r#"{"success":true,"reshare":{"id":"urn:li:share:7517","parent":"urn:li:share:1"}}"#,
        )
        .unwrap();

        assert_eq!(reshared.reshare.id, "urn:li:share:7517");
    }

    #[test]
    fn explains_failures_in_words_a_user_can_act_on() {
        let status = |code| Error::Status {
            code,
            body: "x".repeat(500),
        };

        assert_eq!(
            status(401).to_string(),
            "Publora rejected the API key (401): check it in Settings"
        );
        assert_eq!(
            status(429).to_string(),
            "LinkedIn is limiting this account's comments, likes and reposts for now (429): retry later"
        );
        assert_eq!(
            status(500).to_string(),
            format!("Publora answered 500: {}", "x".repeat(200))
        );
    }
}
