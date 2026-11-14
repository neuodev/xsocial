//! The org's social accounts, as the API keeps them (api/src/socials.rs; docs/publora.md, §3):
//! every account its Publora keys reach, once per org however many keys reach it, with whose
//! each is. Read from the API (remote/socials.rs), sent on as they are to the window and MCP.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::channels::{Owner, Platform};

/// One of the org's accounts.
///
/// ```json
/// { "id": "…", "platformId": "linkedin-Tz9W5i6ZYG", "platform": "linkedin", "name": "Jane Doe",
///   "username": "jane", "pictureUrl": null, "profileUrl": "https://linkedin.com/in/jane",
///   "connectionStatus": "active", "owner": { "kind": "member", "memberId": "…" },
///   "keyIds": ["…"], "seenAt": 1791000000000, … }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PubloraAccount {
    pub id: String,
    /// Publora's id: "linkedin-Tz9W5i6ZYG".
    pub platform_id: String,
    pub platform: Platform,
    pub name: Option<String>,
    pub username: Option<String>,
    pub picture_url: Option<String>,
    pub profile_url: Option<String>,
    /// Publora's word for how it stands: "active", or "reconnect_required" when someone must
    /// connect it again on app.publora.com.
    pub connection_status: Option<String>,
    /// Whose it is: the org's (its page), a member's (their own profile); null while nobody's.
    pub owner: Option<Owner>,
    /// The keys reaching it, by id, oldest first; none once no key does (unreached).
    pub key_ids: Vec<String>,
    /// When a key's sync last saw it.
    pub seen_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Which accounts to list. In JSON: `{ "platform": "linkedin", "key": "<key id>" }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountFilter {
    /// Only those on this platform: "linkedin", "twitter"…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    /// Only those this key reaches, by its id (from list_publora_keys).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}
