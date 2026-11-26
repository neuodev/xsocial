//! What a member hasn't read yet (docs/chat.md, §5), as the API answers it and the desktop reads
//! it for the sidebar's badges and the Dock's count: each conversation with messages after their
//! read mark, how many of those mention them, and each followed thread with replies after theirs.
//! Their own messages are never unread to them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{ConversationId, MessageId};

/// A member's unread, only where there is some. In JSON:
///
/// ```json
/// { "conversations": [{ "conversation": "c1", "unread": 3, "mentions": 1 }],
///   "threads": [{ "conversation": "c1", "root": "m1", "unread": 2 }] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnreadCounts {
    pub conversations: Vec<UnreadConversation>,
    pub threads: Vec<UnreadThread>,
}

/// A conversation with messages after the member's read mark: a channel shows bold, a DM and a
/// mention count a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnreadConversation {
    pub conversation: ConversationId,
    /// Its messages after the mark, replies shown in it included, the member's own aside.
    pub unread: u32,
    /// How many of those mention the member, by name or by `@channel` and `@here`.
    pub mentions: u32,
}

/// A thread the member follows with replies after their mark in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnreadThread {
    pub conversation: ConversationId,
    pub root: MessageId,
    /// Its replies after the mark, the member's own aside.
    pub unread: u32,
}
