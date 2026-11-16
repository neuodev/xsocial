//! The MCP tools on a publication's boost (docs/advocacy.md, §4 and §7): one tool per `AppState`
//! action (state.rs), as the window's commands are (commands/boosts.rs). A table of tools of its
//! own, `boosts_router()`, which mcp.rs joins to the app's. Unasked, the agent only reads a
//! boost: it boosts or unboosts a post, takes a part off one, or tries one again, only when the
//! user asks.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{Server, message};
use crate::models::boosts::{Boost, BoostChoice, Skip};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationArgs {
    /// The publication's id, from list_publications.
    pub publication: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetBoostArgs {
    /// The publication's id, from list_publications.
    pub publication: String,
    /// Whether its advocates engage on it at all; false turns its boost off.
    pub boosted: bool,
    /// The advocates' parts it leaves out, for this post only, all of them (those left out
    /// before but not named here are taken back): `[{ "advocateId": "…", "part": "repost" }]`,
    /// each advocate from list_advocates, each part `reaction`, `repost` or `comment`.
    pub skips: Vec<Skip>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoostPartArgs {
    /// The boost part's id, from get_boost.
    pub id: String,
}

#[tool_router(router = boosts_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Reads a publication's boost: whether it is boosted (`boosted`, false when a member turned it off for this post), the advocates' parts it leaves out (`skips`: `advocateId` and `part`), and its advocates' engagements on each of its LinkedIn posts (`parts`, the org's or a member's own), planned as it is scheduled or published. Each part has its `id`, its `advocateId` (list_advocates), its `channel` (the post's account, \"linkedin-…\"), what it is (`part`: `reaction` with its `reaction`, `repost`, or `comment` with its `text`), `dueAt`, its `status` (`scheduled`, `sending`, `done`, `failed` with its `error`, `cancelled`) and, once sent, the `account` it went out as. Rescheduled, its waiting parts move with the post; back to a draft or deleted, they are cancelled."
    )]
    async fn get_boost(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Boost>, String> {
        let boost = self
            .state
            .publication_boost(&args.publication)
            .await
            .map_err(message)?;
        Ok(Json(boost))
    }

    #[tool(
        description = "Chooses a publication's boost, whole, before it is scheduled or after: whether its advocates engage on it (`boosted`) and which of their parts it leaves out (`skips`, every one of them: read get_boost first and keep those to keep). Once scheduled, a part left out is cancelled, one taken back is planned, and turning it off cancels them all; on a post out already, it only cancels. Returns the publication's boost. Only when the user asks: never boost or unboost a post on your own."
    )]
    async fn set_boost(
        &self,
        Parameters(args): Parameters<SetBoostArgs>,
    ) -> Result<Json<Boost>, String> {
        let choice = BoostChoice {
            boosted: args.boosted,
            skips: args.skips,
        };
        let boost = self
            .state
            .set_publication_boost(&args.publication, &choice)
            .await
            .map_err(message)?;
        Ok(Json(boost))
    }

    #[tool(
        description = "Takes one waiting part of a boost off its post (by its id from get_boost): that advocate's like, repost or comment won't go out on this post, rescheduled or not (it joins the boost's `skips`); their other parts and other posts stay. Returns the publication's boost. Only when the user asks."
    )]
    async fn cancel_boost_part(
        &self,
        Parameters(args): Parameters<BoostPartArgs>,
    ) -> Result<Json<Boost>, String> {
        let boost = self
            .state
            .cancel_boost_part(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(boost))
    }

    #[tool(
        description = "Tries a failed part of a boost again (by its id from get_boost), due now, paced by its advocate's account; the failed one stays as its record. Returns the publication's boost. Only when the user asks."
    )]
    async fn retry_boost_part(
        &self,
        Parameters(args): Parameters<BoostPartArgs>,
    ) -> Result<Json<Boost>, String> {
        let boost = self
            .state
            .retry_boost_part(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(boost))
    }
}
