//! What people did in answer to the user's comments on leads' posts and comments: reacted to one,
//! or replied to it, each a [`Response`] on the comment engagement it answers. The Chrome
//! extension reads them from LinkedIn's notifications ("Jane Doe liked your comment."). The
//! schema is migrations/0046_responses.sql.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::engagements::Reaction;

/// What a response is, with what it carries. In JSON, tagged by its part:
///
/// ```json
/// { "part": "reaction", "reaction": "like" }
/// { "part": "reaction", "reaction": null }
/// { "part": "reply", "text": "Thanks, Ahmed!",
///   "urn": "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274432)" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum Content {
    /// Reacted to the comment; `None` when LinkedIn does not say how ("Jane Doe and 1 other
    /// reacted to your comment.").
    Reaction { reaction: Option<Reaction> },
    /// Replied to the comment with `text`, perhaps cut short, as the comment `urn` on LinkedIn.
    Reply { text: String, urn: String },
}

/// Who made a response, as the notification names them, with their profile when it links one.
///
/// ```json
/// { "name": "Ahmed Nagib", "url": "https://www.linkedin.com/in/anagib" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub name: String,
    pub url: Option<String>,
}

/// One response, as stored. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "engagementId": "…", "part": "reaction", "reaction": "like",
///   "by": { "name": "Jane Doe", "url": "https://www.linkedin.com/in/jane-doe" },
///   "byLead": true, "madeAt": 1791000000000, "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub id: String,
    /// The user's comment it answers.
    pub engagement_id: String,
    #[serde(flatten)]
    pub content: Content,
    pub by: Person,
    /// Whether the lead made it: their profile is the one `by` links.
    pub by_lead: bool,
    /// About when it was made on LinkedIn, in milliseconds.
    pub made_at: i64,
    pub created_at: i64,
}
