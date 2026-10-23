//! Chats with the Xsocial agent: conversations about whatever the user wants, each in one Claude
//! Code session that keeps its memory. Their messages are in `models::messages`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// A chat's title from its first message, shared with the API (packages/core).

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    /// The start of its first message; `None` until the user writes in it.
    pub title: Option<String>,
    pub created_at: i64,
    /// When its last message was written.
    pub updated_at: i64,
}
