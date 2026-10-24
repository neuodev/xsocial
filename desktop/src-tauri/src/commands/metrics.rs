//! The window's commands on how the org's content did: thin wrappers over `AppState`'s actions
//! (state/metrics.rs), which the MCP tools wrap too (mcp/publications.rs). The window calls them
//! through `api.ts`.

use std::sync::Arc;

use tauri::State;
use xsocial_core::insights::answer::Insights;
use xsocial_core::metrics::{ChannelStats, PublicationMetrics};
use xsocial_core::publications::Span;

use super::Result;
use crate::state::AppState;

/// How a publication did on each of its channels, each post linked.
#[tauri::command]
pub async fn publication_metrics(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<PublicationMetrics> {
    state.publication_metrics(&id).await
}

/// What the org's posts that went out within a span say.
#[tauri::command]
pub async fn content_insights(state: State<'_, Arc<AppState>>, span: Span) -> Result<Insights> {
    state.content_insights(span).await
}

/// A channel's followers, and on LinkedIn its posts' totals.
#[tauri::command]
pub async fn channel_stats(
    state: State<'_, Arc<AppState>>,
    channel: String,
) -> Result<ChannelStats> {
    state.channel_stats(&channel).await
}
