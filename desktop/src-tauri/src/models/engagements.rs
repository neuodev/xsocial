//! What was done on LinkedIn on a lead's post or comment: a reaction, a repost or a comment (a
//! reply is a comment too), each an [`Engagement`], whoever made it ([`Source`]). The schema, and
//! how engagements relate to proposals and schedules, is migrations/0036_schedules.sql.
//!
//! An engagement is a fact about LinkedIn, so it is tied to the activity it is on, not to a
//! proposal: the Chrome extension only knows which post the user liked. Taking a reaction back
//! keeps it, marked undone (`undone_at`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// What an engagement is (its reaction among them), where the app learned of it, and the rules
// engagements are told apart by, shared with the API (packages/core).
pub use xsocial_core::engagements::{ByHand, Content, Reaction, Source, comment_id_of, post_id_of};

/// One thing done on LinkedIn, as stored. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "activityId": "…", "part": "reaction", "reaction": "like",
///   "linkedinUrn": null, "source": "extension", "madeAt": 1791000000000, "undoneAt": null,
///   "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Engagement {
    /// Its UUID.
    pub id: String,
    /// The lead's post or comment it is on.
    pub activity_id: String,
    /// What was done: a reaction (which one), a repost or a comment (its text), as `part` and
    /// its fields in JSON: `{ "part": "reaction", "reaction": "like" }`.
    #[serde(flatten)]
    pub content: Content,
    /// The post or comment it made on LinkedIn, when known (always through Publora).
    pub linkedin_urn: Option<String>,
    /// Where the app learned of it: it made it, or the user did and something told it.
    pub source: Source,
    /// When it was done on LinkedIn, in milliseconds.
    pub made_at: i64,
    /// When a reaction was taken back on LinkedIn; `None` while it stands, and for anything else.
    pub undone_at: Option<i64>,
    /// When the app recorded it, in milliseconds.
    pub created_at: i64,
}
