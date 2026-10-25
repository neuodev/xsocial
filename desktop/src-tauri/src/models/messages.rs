//! The messages of a chat with the Xsocial agent (`models::chats`): what the user wrote, what the
//! agent answered, why it could not answer when it could not, and every tool it called while
//! answering, as it happened. A message can carry a proposal, or a snapshot of an idea or a
//! publication, which the chat shows as its card.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::images::Attached;
use crate::uploads::SentFile;

// Who a message is from, where a tool call stands, and what a message is about, shared with the
// API (packages/core).
pub use xsocial_core::messages::{Attachment, AttachmentRef, Compacted, Role, ToolStatus};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    /// What was said; for a tool, its name, e.g. "list_proposals".
    pub text: String,
    /// What the agent gave the tool; only for a tool.
    pub tool_input: Option<Value>,
    /// Where the tool call stands; only for a tool.
    pub tool_status: Option<ToolStatus>,
    /// What the tool returned, as text: its JSON, or why it failed. Only for a tool once it
    /// returned, and not for one recorded before this was kept.
    pub tool_output: Option<String>,
    /// The proposal it carries, shown as its card: the one the user asked to revise, or the one
    /// a tool read or rewrote.
    pub proposal_id: Option<String>,
    /// The images the user sent with it, in order (`models::images`); none for any other.
    pub images: Vec<Attached>,
    /// The files the user sent with it, in order, which its text names by place (`file:0`,
    /// src/uploads.rs); none for any other.
    #[serde(default)]
    pub files: Vec<SentFile>,
    /// The page open in Chrome the user sent with it (@page in the extension's panel); `None`
    /// for any other.
    pub page: Option<PageRef>,
    /// What it references, each as it stood then (at most 10): on the user's message, the ideas
    /// and posts they gave the agent as context; on a tool call, what the tool made or read (the
    /// post it drafted), shown as its card. Empty for any other.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// For a compaction (its text the summary the agent goes on from): how many tokens the chat
    /// held before it, and the summary after. `None` for any other.
    #[serde(default)]
    pub compacted: Option<Compacted>,
    pub created_at: i64,
}

/// Which page a message carried, as the chat names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageRef {
    /// "Jane Doe | LinkedIn".
    pub title: String,
    /// "https://www.linkedin.com/in/jane-doe/".
    pub url: String,
}
