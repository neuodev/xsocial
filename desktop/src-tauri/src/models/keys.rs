//! The org's Publora keys, as the API keeps them (api/src/keys.rs; docs/publora.md, §2): every
//! one the org's, brought by its admins, only ever answered as its hint. Read from the API
//! (remote/keys.rs), sent on as they are to the window and MCP.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One of the org's Publora keys: never its value, only its hint.
///
/// ```json
/// { "id": "…", "name": "Agency", "hint": "sk_pub_4b…5m", "publishes": false,
///   "status": "working", "syncedAt": 1791000000000, "createdBy": "…",
///   "createdAt": 1791000000000, "updatedAt": 1791000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PubloraKey {
    pub id: String,
    /// What the org calls it: "Agency", once per org whatever its case.
    pub name: String,
    /// Its first 12 and last 4 characters, the middle hidden.
    pub hint: String,
    /// Whether the org's posts live in its Publora: one key of the org's at most.
    pub publishes: bool,
    /// How it stood at its last sync.
    pub status: KeyStatus,
    /// When its accounts were last read from Publora; null before its first sync.
    pub synced_at: Option<i64>,
    /// The admin who brought it.
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// How a key stood at its last sync: Publora took it (`working`), or refused it (`refused`), its
/// value to be saved again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum KeyStatus {
    Working,
    Refused,
}

/// What bringing a key answered: it, and the org's keys of the same value (the same key may be
/// brought twice, under another name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddedKey {
    pub key: PubloraKey,
    pub same_as: Vec<PubloraKey>,
}

/// A change to a key, each part left out staying as it was. In JSON: `{ "name": "Agency EU" }`,
/// `{ "key": "sk_…" }`, `{ "publishes": true }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyChange {
    /// Its new name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its new value, from app.publora.com, in place of the old one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Only true: the org's posts go out through this key from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publishes: Option<bool>,
}
