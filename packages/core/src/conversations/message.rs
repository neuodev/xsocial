//! A message in a conversation as the API answers it and the desktop reads it (docs/chat.md,
//! §3): what a member wrote, its files and reactions, and on a thread's root, the line under it
//! ("3 replies").

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{ConversationId, MessageFileId, MessageId, UserId};

/// The longest a message's text is, in characters, as Slack's.
pub const MAX_TEXT_CHARS: usize = 40_000;

/// How many of a thread's repliers its root keeps, the first to reply: their avatars on the
/// "3 replies" line under it.
pub const MAX_REPLIERS: usize = 3;

/// A message, in a conversation or a thread. In JSON:
///
/// ```json
/// { "id": "m1", "conversation": "c1", "author": "u1", "thread": null,
///   "text": "Shipping Friday, @[Omar](member:u2)?", "alsoInConversation": false,
///   "createdAt": 1792000000000, "editedAt": null, "deletedAt": null,
///   "replies": { "count": 2, "lastAt": 1792000060000, "repliers": ["u2"] },
///   "reactions": [{ "emoji": "👍", "members": ["u2", "u3"] }],
///   "files": [{ "id": "f1", "name": "plan.pdf", "mediaType": "application/pdf", "size": 52011 }] }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: MessageId,
    /// The conversation it was written in.
    pub conversation: ConversationId,
    /// The member who wrote it, the only one who edits or deletes it.
    pub author: UserId,
    /// The root it replies to, in its thread; `None` for a message in the conversation itself.
    /// A root is never a reply: threads don't nest.
    pub thread: Option<MessageId>,
    /// Markdown, as the app's editors write it, mentions included (mentions.rs), up to
    /// [`MAX_TEXT_CHARS`] characters; empty once deleted.
    pub text: String,
    /// On a reply, whether it shows in the conversation too ("Also send to #sales"); always
    /// false on a root.
    pub also_in_conversation: bool,
    pub created_at: i64,
    /// When its author last edited it, shown "(edited)"; `None` if never. No earlier text is kept.
    pub edited_at: Option<i64>,
    /// When its author deleted it. Only a root with replies is still answered after: "This
    /// message was deleted", its replies under it. Any other message deleted is gone.
    pub deleted_at: Option<i64>,
    /// On a root with replies, the line under it; `None` on any other message.
    pub replies: Option<Replies>,
    /// Its reactions, each emoji once, in the order first given.
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    /// The files sent with it, in the order attached.
    #[serde(default)]
    pub files: Vec<MessageFile>,
}

/// The line under a thread's root: "3 replies", the first repliers' avatars, "Last reply 2h ago".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Replies {
    /// How many replies its thread has, those deleted aside.
    pub count: u32,
    /// When the last reply was written.
    pub last_at: i64,
    /// The first [`MAX_REPLIERS`] members to reply, in the order they first did.
    pub repliers: Vec<UserId>,
}

/// One emoji given to a message, and who gave it, each member once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    /// The emoji itself, as typed or picked: "👍".
    pub emoji: String,
    /// The members who gave it, in the order they did.
    pub members: Vec<UserId>,
}

/// A file sent with a message, its bytes in R2 (`orgs/<org>/conversations/<conversation>/<id>`),
/// read through the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageFile {
    pub id: MessageFileId,
    /// Its name as it was sent: "plan.pdf".
    pub name: String,
    /// What it holds, as a media type: "application/pdf".
    pub media_type: String,
    /// Its size in bytes.
    pub size: u64,
}

/// A page of a conversation's messages, the newest first, and the id of the next page's first
/// (older) message; `None` after the oldest. In JSON: `{ "messages": [Message], "next": "m40" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub next: Option<MessageId>,
}

/// A page of a thread: its root, a page of its replies, the oldest first, and the id of the next
/// page's first (newer) reply; `None` after the newest. In JSON:
/// `{ "root": Message, "replies": [Message], "next": null }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadPage {
    pub root: Message,
    pub replies: Vec<Message>,
    pub next: Option<MessageId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_message_with_no_reactions_or_files_as_having_none() {
        let answered = r#"{ "id": "m1", "conversation": "c1", "author": "u1", "thread": null,
            "text": "Hi", "alsoInConversation": false, "createdAt": 1, "editedAt": null,
            "deletedAt": null, "replies": null }"#;

        let message: Message = serde_json::from_str(answered).unwrap();

        assert!(message.reactions.is_empty());
        assert!(message.files.is_empty());
        assert_eq!(message.thread, None);
    }
}
