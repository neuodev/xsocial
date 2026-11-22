//! The Chrome extension's tool for opening the LinkedIn pages the app hands it (src/opens.rs):
//! its service worker keeps one request waiting, answered as soon as the window or the agent
//! opens a LinkedIn page, so the extension opens it and counts it as Xsocial's visit
//! (docs/visits.md, §2). A table of tools of its own, `opens_router()`, which mcp.rs joins to
//! the extension's alone: Claude never waits on it.

use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Serialize;

use super::Server;
use crate::opens::PageToOpen;

/// The page the extension should open, as wait_for_page_to_open returns it; `page` is null
/// when none came in time.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PageWaitedFor {
    pub page: Option<PageToOpen>,
}

#[tool_router(router = opens_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Waits up to 25 seconds for a LinkedIn page the app wants opened (its `url`, and its `origin`: `window` or `agent`), and returns it as soon as one comes; `page` is null when none did. Ask again at once after each answer. For the Chrome extension, which opens the page and counts its load as Xsocial's visit."
    )]
    async fn wait_for_page_to_open(&self) -> Result<Json<PageWaitedFor>, String> {
        let page = self.state.wait_for_page_to_open().await;
        Ok(Json(PageWaitedFor { page }))
    }
}
