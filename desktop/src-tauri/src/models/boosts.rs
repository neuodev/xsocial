//! A publication's boost, as the API keeps it (api/src/boosts.rs; docs/advocacy.md, §4): whether
//! it is boosted, the advocates' parts it leaves out, and its advocates' parts on each of its
//! LinkedIn posts, each a schedule the API's publisher sends as the advocate's account. Read from
//! the API (remote/boosts.rs), sent on as they are to the window and MCP.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::engagements::{Content, Part};
use crate::models::schedules::Status;

/// A publication's boost. In JSON: `{ "boosted": true, "skips": [{ "advocateId": "…", "part":
/// "repost" }], "parts": [{ "id": "…", … }] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Boost {
    /// Whether it is boosted: false when a member turned it off for this post.
    pub boosted: bool,
    /// The advocates' parts it leaves out, for this post only.
    pub skips: Vec<Skip>,
    /// Its parts planned, on each channel, finished ones included; none before it is scheduled.
    pub parts: Vec<BoostPart>,
}

/// An advocate's part a publication leaves out. In JSON: `{ "advocateId": "…", "part":
/// "repost" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Skip {
    /// The advocate, from list_advocates.
    pub advocate_id: String,
    /// `reaction`, `repost` or `comment`.
    pub part: Part,
}

/// What is chosen of a publication's boost, whole, replacing the choice before: whether it is
/// boosted, and the parts it leaves out. In JSON: `{ "boosted": true, "skips": […] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoostChoice {
    pub boosted: bool,
    pub skips: Vec<Skip>,
}

/// One part of a boost: an advocate's reaction, repost or comment on one channel's post. In JSON,
/// its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "advocateId": "…", "publicationId": "…", "channel": "linkedin-jane",
///   "part": "reaction", "reaction": "like", "dueAt": 1791000000000, "status": "scheduled",
///   "account": null, "error": null, "createdAt": 1790999000000, "updatedAt": 1790999000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BoostPart {
    pub id: String,
    /// The advocate whose account sends it (from list_advocates).
    pub advocate_id: String,
    /// The publication (Publora's post group id) and the channel whose post it engages on.
    pub publication_id: String,
    pub channel: String,
    #[serde(flatten)]
    pub content: Content,
    /// When it goes, in milliseconds; for one sent, when it was due.
    pub due_at: i64,
    /// `scheduled`, `sending`, `done`, `failed` or `cancelled`.
    pub status: Status,
    /// The account it went out as ("linkedin-tom"), once sent; null before.
    pub account: Option<String>,
    /// Why it failed; null unless it did.
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
