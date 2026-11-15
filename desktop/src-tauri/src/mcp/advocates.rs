//! The MCP tools on the org's advocates (docs/advocacy.md, §3 and §7): one tool per `AppState`
//! action (state.rs), as the window's commands are (commands/advocates.rs). A table of tools of
//! its own, `advocates_router()`, which mcp.rs joins to the app's. Unasked, the agent only reads
//! them: it chooses, changes and removes an advocate only when the user asks.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Removed, Server, message};
use crate::models::advocates::{Advocate, AdvocateChange};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAdvocatesArgs {
    /// The accounts to choose, by their ids from list_publora_accounts: LinkedIn ones only.
    pub account_ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdvocateChangeArgs {
    /// The advocate's id, from list_advocates.
    pub id: String,
    /// What changes; each part left out stays as it was.
    pub change: AdvocateChange,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdvocateArgs {
    /// The advocate's id, from list_advocates.
    pub id: String,
}

/// Some of the org's advocates, as list_advocates and add_advocates return them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct AdvocateList {
    pub advocates: Vec<Advocate>,
}

#[tool_router(router = advocates_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Lists the org's advocates: LinkedIn accounts of its people, chosen from its accounts (list_publora_accounts, across every Publora key) to engage on the org's posts. Each has its `id`, its `accountId` (the account's name, picture and owner are in list_publora_accounts), what they commit to on each post (`reacts`, `comments`, `reposts`: at least one), `about` (who they are and how they write, for their comments; null when nobody said), `pausedAt` (on leave, left out of new boosts; null while active), and who chose them and last changed them (`createdBy`, `updatedBy`, user ids from list_org_members)."
    )]
    async fn list_advocates(&self) -> Result<Json<AdvocateList>, String> {
        let advocates = self.state.advocates().await.map_err(message)?;
        Ok(Json(AdvocateList { advocates }))
    }

    #[tool(
        description = "Chooses accounts as the org's advocates, many at once, by their ids from list_publora_accounts (LinkedIn ones only): each commits to every part (a reaction, a comment, a repost) until changed. An admin chooses any; a member only their own account. Those already advocates stay as they are. Returns the advocates of those accounts. Only when the user asks: an advocate engages in a real person's name."
    )]
    async fn add_advocates(
        &self,
        Parameters(args): Parameters<NewAdvocatesArgs>,
    ) -> Result<Json<AdvocateList>, String> {
        let advocates = self
            .state
            .add_advocates(&args.account_ids)
            .await
            .map_err(message)?;
        Ok(Json(AdvocateList { advocates }))
    }

    #[tool(
        description = "Changes one advocate (by its id from list_advocates): what they commit to (`change.reacts`, `change.comments`, `change.reposts`: turning one off opts them out of it, one at least stays on), who they are and how they write (`change.about`, up to 1,000 characters; null forgets it), or pauses them (`change.paused`: true while on leave, false back). An admin changes any; a member only their own. Returns the advocate. Only on the user's word, or that person's."
    )]
    async fn update_advocate(
        &self,
        Parameters(args): Parameters<AdvocateChangeArgs>,
    ) -> Result<Json<Advocate>, String> {
        let updated_advocate = self
            .state
            .update_advocate(&args.id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(updated_advocate))
    }

    #[tool(
        description = "Removes one advocate (by its id from list_advocates): their account stays the org's, no longer engaging on its posts. An admin removes any; a member only their own. Only when the user asks to remove them."
    )]
    async fn remove_advocate(
        &self,
        Parameters(args): Parameters<AdvocateArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_advocate(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}
