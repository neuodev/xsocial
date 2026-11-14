//! The MCP tools on the org's Publora keys and the social accounts they reach (docs/publora.md):
//! one tool per `AppState` action (state.rs), as the window's commands are (commands.rs). A
//! key's value goes in (add_publora_key, update_publora_key) and never out: every answer holds
//! only its hint. A table of tools of its own, `publora_router()`, which mcp.rs joins to the
//! app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::channels::Owner;

use super::{Removed, Server, message};
use crate::models::keys::{AddedKey, KeyChange, PubloraKey};
use crate::models::socials::{AccountFilter, PubloraAccount};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewKeyArgs {
    /// What the org calls it, once per org: "Agency".
    pub name: String,
    /// The key itself, as the user gave it from app.publora.com (Settings, then API).
    pub key: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyChangeArgs {
    /// The key's id, from list_publora_keys.
    pub id: String,
    /// What changes; each part left out stays as it was.
    pub change: KeyChange,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyArgs {
    /// The key's id, from list_publora_keys.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountOwnerArgs {
    /// The account's id, from list_publora_accounts.
    pub id: String,
    /// Whose it is: `{ "kind": "org" }` (the org's own page), `{ "kind": "member", "memberId":
    /// "…" }` (a member's own profile, a user id from list_org_members), or null for nobody's.
    pub owner: Option<Owner>,
}

/// The org's keys, as list_publora_keys returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct KeyList {
    pub keys: Vec<PubloraKey>,
}

/// The org's accounts, as list_publora_accounts returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct AccountList {
    pub accounts: Vec<PubloraAccount>,
}

#[tool_router(router = publora_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Lists the org's Publora keys, in the order they were brought: each an `id`, the `name` the org calls it, only a `hint` of the key (its middle hidden: the key itself is never shown), whether it `publishes` (the org's posts live in that key's Publora; one key at most), its `status` at its last sync (`working`, or `refused` when Publora refused it: its value must be saved again) and `syncedAt`. Every key is the org's; the same key may be brought twice."
    )]
    async fn list_publora_keys(&self) -> Result<Json<KeyList>, String> {
        let keys = self.state.publora_keys().await.map_err(message)?;
        Ok(Json(KeyList { keys }))
    }

    #[tool(
        description = "Brings a Publora key into the org as `name` (admins only): the org's first key publishes its posts, and its accounts are read at once (list_publora_accounts). Returns it, and `sameAs`, the org's keys of the same value. Only when the user gives the key and asks; never read it back to them."
    )]
    async fn add_publora_key(
        &self,
        Parameters(args): Parameters<NewKeyArgs>,
    ) -> Result<Json<AddedKey>, String> {
        let added_key = self
            .state
            .add_publora_key(&args.name, &args.key)
            .await
            .map_err(message)?;
        Ok(Json(added_key))
    }

    #[tool(
        description = "Changes one of the org's keys (admins only): renames it (`change.name`), replaces its value (`change.key`, from app.publora.com; its accounts read again), or makes it the one the org's posts go out through (`change.publishes`: true; the members' LinkedIn connections are then chosen again). Returns the key. Only when the user asks."
    )]
    async fn update_publora_key(
        &self,
        Parameters(args): Parameters<KeyChangeArgs>,
    ) -> Result<Json<PubloraKey>, String> {
        let updated_key = self
            .state
            .update_publora_key(&args.id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(updated_key))
    }

    #[tool(
        description = "Removes one of the org's keys (admins only). Its accounts stay, reached by the org's other keys or by none; the publishing key takes the org's posts' Publora with it until another publishes. Only when the user asks to remove it."
    )]
    async fn remove_publora_key(
        &self,
        Parameters(args): Parameters<KeyArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .delete_publora_key(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Reads one key's accounts from its Publora now, rather than within the 10 minutes list_publora_accounts waits between reads. Returns the key as its sync left it (`refused` when Publora refused it)."
    )]
    async fn sync_publora_key(
        &self,
        Parameters(args): Parameters<KeyArgs>,
    ) -> Result<Json<PubloraKey>, String> {
        let synced_key = self
            .state
            .sync_publora_key(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(synced_key))
    }

    #[tool(
        description = "Lists the org's social accounts: every account its Publora keys reach, once each however many keys reach it, by name. Each has its `id`, Publora's `platformId` (\"linkedin-Tz9W5i6ZYG\"), `platform`, name, username, picture and profile link, `connectionStatus` (`reconnect_required` when someone must connect it again on app.publora.com), its `owner` (`{ kind: org }`, `{ kind: member, memberId }`, or null when nobody's) and `keyIds`, the keys reaching it ([] when none does any more). `filter.platform` (\"linkedin\") and `filter.key` (a key's id) narrow it."
    )]
    async fn list_publora_accounts(
        &self,
        Parameters(filter): Parameters<AccountFilter>,
    ) -> Result<Json<AccountList>, String> {
        let accounts = self
            .state
            .publora_accounts(&filter)
            .await
            .map_err(message)?;
        Ok(Json(AccountList { accounts }))
    }

    #[tool(
        description = "Says whose one of the org's accounts is (by its id from list_publora_accounts): the org's (`{ kind: org }`, its page) or a member's (`{ kind: member, memberId }`, their own profile), or nobody's (null). An admin sets any; a member only takes an account nobody has as their own, or lets theirs go. Returns the account, with its owner. Only when the user says whose it is."
    )]
    async fn set_publora_account_owner(
        &self,
        Parameters(args): Parameters<AccountOwnerArgs>,
    ) -> Result<Json<PubloraAccount>, String> {
        let owned_account = self
            .state
            .set_publora_account_owner(&args.id, args.owner.as_ref())
            .await
            .map_err(message)?;
        Ok(Json(owned_account))
    }
}
