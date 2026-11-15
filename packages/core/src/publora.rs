//! Publora's API (https://docs.publora.com), as the publisher uses it, in the part that is pure:
//! where on LinkedIn a comment, reaction or repost goes ([`target`], from what Apify collected),
//! the names Publora gives reactions ([`reaction_type`]), its answers' shapes, and its refusals
//! in words a user can act on ([`refusal`]). The desktop (its publora.rs) and the API (its
//! publora.rs) each send the requests with their own HTTP client.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::activities::Kind;
use crate::channels::{Channel, Platform};
use crate::engagements::Reaction;

/// Where Publora's API is.
pub const API: &str = "https://api.publora.com/api/v1";

/// The header each request carries the account's key in.
pub const KEY_HEADER: &str = "x-publora-key";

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

/// `GET /platform-connections`'s answer: every platform the account connected.
#[derive(Deserialize)]
pub struct Connections {
    pub connections: Vec<Connection>,
}

impl Connections {
    /// Its LinkedIn accounts, which engagements are sent as; its other platforms (X, Instagram,
    /// …) are left out.
    pub fn linkedin(self) -> Vec<Connection> {
        self.channels()
            .into_iter()
            .filter(|channel| channel.platform == Platform::Linkedin)
            .map(|channel| channel.connection)
            .collect()
    }

    /// Its accounts on every platform we publish to, each with its platform: the org's
    /// channels, nobody's until the API reads whose each is. One on a platform we don't know yet
    /// is left out (`Platform::of`).
    pub fn channels(self) -> Vec<Channel> {
        self.connections
            .into_iter()
            .filter_map(|connection| {
                Platform::of(&connection.platform_id).map(|platform| Channel {
                    platform,
                    connection,
                    owner: None,
                })
            })
            .collect()
    }
}

/// `POST /linkedin-comments`'s answer: `{ "comment": { "commentUrn": "urn:li:comment:(…)" } }`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub comment: CreatedComment,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedComment {
    pub comment_urn: String,
}

/// `POST /linkedin-reshare`'s answer: `{ "reshare": { "id": "urn:li:share:…" } }`. Not strict:
/// only the id is read, and Publora may add fields.
#[derive(Deserialize)]
pub struct Reshared {
    pub reshare: Reshare,
}

#[derive(Deserialize)]
pub struct Reshare {
    pub id: String,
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

/// Why Publora (or LinkedIn, through it) refused a request, answering `code` with `body`, in
/// the words a failed schedule records, saying what to do about it.
///
/// | code | says                                                         |
/// | ---- | ------------------------------------------------------------ |
/// | 401  | the key was rejected: check it in Settings                   |
/// | 403  | refused: is API access on for the Publora plan?              |
/// | 404  | the LinkedIn connection is gone: choose it again in Settings |
/// | 429  | LinkedIn is limiting the account: retry later                |
/// | 500  | "Publora answered 500: " and the start of the body           |
pub fn refusal(code: u16, body: &str) -> String {
    match code {
        401 => "Publora rejected the API key (401): check it in Settings".to_string(),
        403 => format!(
            "Publora or LinkedIn refused (403), is API access on for your Publora plan? {}",
            excerpt(body)
        ),
        404 => "Publora no longer has that LinkedIn connection (404): choose it again in Settings"
            .to_string(),
        429 => "LinkedIn is limiting this account's comments, likes and reposts for now (429): retry later"
            .to_string(),
        code => format!("Publora answered {code}: {}", excerpt(body)),
    }
}

/// How long LinkedIn, through Publora, asks an account to wait after a 429, in milliseconds: the
/// answer's `retryAfter` seconds (Publora's `LINKEDIN_RATE_LIMITED`, as a number or numeric
/// text), else its `Retry-After` header's; `None` when neither says (a header giving a date
/// counts as none).
///
/// | body                                                    | header | wait      |
/// | ------------------------------------------------------- | ------ | --------- |
/// | `{"error":"LINKEDIN_RATE_LIMITED","retryAfter":3600}`   | none   | 3,600,000 |
/// | `{"retryAfter":"120"}`                                  | "30"   | 120,000   |
/// | `{"error":"refused"}`                                   | "90"   | 90,000    |
/// | `not json`                                              | none   | none      |
/// | `{"retryAfter":-5}`                                     | none   | none      |
pub fn retry_after(body: &str, header: Option<&str>) -> Option<i64> {
    // Whole seconds, from a JSON number or text: 3600 or "3600" → 3600; none below zero.
    let seconds = |value: &Value| match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    let from_body = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|answer| answer.get("retryAfter").and_then(seconds));
    let from_header = header.and_then(|text| text.trim().parse::<f64>().ok());
    from_body
        .or(from_header)
        .filter(|seconds| *seconds >= 0.0)
        .map(|seconds| (seconds * 1000.0).round() as i64)
}

// The start of an error body, enough to recognise it without filling the schedule's row.
fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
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
    use serde_json::json;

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
            "connectionStatus":"active","lastError":null},
            {"platformId":"twitter-1","username":"jd"}]}"#,
        )
        .unwrap();
        let created: Created = serde_json::from_str(
            r#"{"success":true,"comment":{"id":"7516","commentUrn":"urn:li:comment:(urn:li:activity:1,7516)",
            "message":"Agreed","created":{"time":1791581276882}}}"#,
        )
        .unwrap();

        let linkedin = connections.linkedin();
        assert_eq!(linkedin.len(), 1);
        assert_eq!(linkedin[0].platform_id, "linkedin-Tz9W5i6ZYG");
        assert_eq!(
            created.comment.comment_urn,
            "urn:li:comment:(urn:li:activity:1,7516)"
        );
    }

    #[test]
    fn reads_connections_on_every_platform_it_knows() {
        let connections: Connections = serde_json::from_str(
            r#"{"connections":[{"platformId":"linkedin-Tz9W5i6ZYG"},{"platformId":"twitter-1",
            "username":"jd"},{"platformId":"myspace-1"},{"platformId":"threads-2"}]}"#,
        )
        .unwrap();

        let channels = connections.channels();
        let read: Vec<(Platform, &str)> = channels
            .iter()
            .map(|channel| (channel.platform, channel.connection.platform_id.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (Platform::Linkedin, "linkedin-Tz9W5i6ZYG"),
                (Platform::Twitter, "twitter-1"),
                (Platform::Threads, "threads-2"),
            ]
        );
        // Written as the API answers it: Publora's fields beside the platform, and whose it is,
        // nobody's until the API reads the org's owners.
        assert_eq!(
            serde_json::to_value(&channels[1]).unwrap(),
            serde_json::json!({ "platform": "twitter", "platformId": "twitter-1",
                "displayName": null, "username": "jd", "profileImageUrl": null,
                "profileUrl": null, "connectionStatus": null, "owner": null })
        );
    }

    // As docs.publora.com/guides/error-codes gives LINKEDIN_RATE_LIMITED.
    #[test]
    fn reads_how_long_linkedin_asks_to_wait() {
        let limited = r#"{"error":"LINKEDIN_RATE_LIMITED","retryAfter":3600}"#;

        assert_eq!(retry_after(limited, None), Some(3_600_000));
        assert_eq!(
            retry_after(r#"{"retryAfter":"120"}"#, Some("30")),
            Some(120_000)
        );
        assert_eq!(
            retry_after(r#"{"error":"refused"}"#, Some("90")),
            Some(90_000)
        );
        assert_eq!(retry_after("not json", None), None);
        assert_eq!(retry_after(r#"{"retryAfter":-5}"#, None), None);
        assert_eq!(retry_after("", Some("Wed, 21 Oct 2026 07:28:00 GMT")), None);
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
    fn explains_refusals_in_words_a_user_can_act_on() {
        let body = "x".repeat(500);

        assert_eq!(
            refusal(401, &body),
            "Publora rejected the API key (401): check it in Settings"
        );
        assert_eq!(
            refusal(429, &body),
            "LinkedIn is limiting this account's comments, likes and reposts for now (429): retry later"
        );
        assert_eq!(
            refusal(500, &body),
            format!("Publora answered 500: {}", "x".repeat(200))
        );
    }
}
