//! The org's advocates, as the API keeps them (api/src/advocates.rs; docs/advocacy.md, §3):
//! LinkedIn accounts of the org's people, chosen from its accounts (models/socials.rs) to engage
//! on its publications, each with what they commit to. Read from the API (remote/advocates.rs),
//! sent on as they are to the window and MCP.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One of the org's advocates.
///
/// ```json
/// { "id": "…", "accountId": "…", "reacts": true, "comments": true, "reposts": false,
///   "about": "Head of Sales; short, warm", "pausedAt": null, "createdBy": "…",
///   "updatedBy": "…", "createdAt": 1791000000000, "updatedAt": 1791000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Advocate {
    pub id: String,
    /// The account they engage as, by its id (from list_publora_accounts).
    pub account_id: String,
    /// What they commit to on each of the org's posts: a reaction, a comment, a repost; one at
    /// least.
    pub reacts: bool,
    pub comments: bool,
    pub reposts: bool,
    /// Who they are and how they write, for their comments; null when nobody said.
    pub about: Option<String>,
    /// When they were paused (on leave: left out of new boosts); null while active.
    pub paused_at: Option<i64>,
    /// Who chose them, and who last changed what they commit to (user ids).
    pub created_by: String,
    pub updated_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// What changes of an advocate: each part given replaces what it had, each left out stays.
/// In JSON: `{ "reposts": false }`, `{ "about": "Head of Sales…" }`, `{ "about": null }`,
/// `{ "paused": true }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdvocateChange {
    /// Whether they react to each of the org's posts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reacts: Option<bool>,
    /// Whether they comment on each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<bool>,
    /// Whether they repost each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reposts: Option<bool>,
    /// Who they are and how they write, up to 1,000 characters ("Head of Sales, 12 years in
    /// logistics; short, warm, no emoji"); null or blank forgets it.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub about: Option<Option<String>>,
    /// True pauses them (on leave: left out of new boosts), false brings them back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}
