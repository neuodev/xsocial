//! The MCP tools on a publication's boost (docs/advocacy.md, §4 and §7): one tool per `AppState`
//! action (state.rs), as the window's commands are (commands/boosts.rs). A table of tools of its
//! own, `boosts_router()`, which mcp.rs joins to the app's. Unasked, the agent only reads a
//! boost: it takes a part off a post, or tries one again, only when the user asks.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Server, message};
use crate::models::boosts::BoostPart;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationArgs {
    /// The publication's id, from list_publications.
    pub publication: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoostPartArgs {
    /// The boost part's id, from get_boost.
    pub id: String,
}

/// A publication's boost, as get_boost, cancel_boost_part and retry_boost_part return it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Boost {
    pub parts: Vec<BoostPart>,
}

#[tool_router(router = boosts_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Reads a publication's boost: its advocates' engagements on each of its LinkedIn posts (the org's, or a member's own), planned as it is scheduled or published. Each part has its `id`, its `advocateId` (list_advocates), its `channel` (the post's account, \"linkedin-…\"), what it is (`part`: `reaction` with its `reaction`, `repost`, or `comment` with its `text`), `dueAt`, its `status` (`scheduled`, `sending`, `done`, `failed` with its `error`, `cancelled`) and, once sent, the `account` it went out as. Rescheduled, its waiting parts move with the post; back to a draft or deleted, they are cancelled."
    )]
    async fn get_boost(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Boost>, String> {
        let parts = self
            .state
            .publication_boost(&args.publication)
            .await
            .map_err(message)?;
        Ok(Json(Boost { parts }))
    }

    #[tool(
        description = "Takes one waiting part of a boost off its post (by its id from get_boost): that advocate's like, repost or comment won't go out on this post; their other parts and other posts stay. Returns the publication's boost. Only when the user asks."
    )]
    async fn cancel_boost_part(
        &self,
        Parameters(args): Parameters<BoostPartArgs>,
    ) -> Result<Json<Boost>, String> {
        let parts = self
            .state
            .cancel_boost_part(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Boost { parts }))
    }

    #[tool(
        description = "Tries a failed part of a boost again (by its id from get_boost), due now, paced by its advocate's account; the failed one stays as its record. Returns the publication's boost. Only when the user asks."
    )]
    async fn retry_boost_part(
        &self,
        Parameters(args): Parameters<BoostPartArgs>,
    ) -> Result<Json<Boost>, String> {
        let parts = self
            .state
            .retry_boost_part(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Boost { parts }))
    }
}
