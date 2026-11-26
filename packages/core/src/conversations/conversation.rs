//! A conversation as the API answers it and the desktop reads it (docs/chat.md, §3): a channel or
//! a DM, and who is in it. What each member keeps of it (what they read, muted, hidden) is theirs
//! alone, and answered apart.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::access::ChannelAccess;
use super::kind::ConversationKind;
use crate::ids::{ConversationId, UserId};

/// The longest a channel's topic is, in characters, as Slack's.
pub const MAX_TOPIC_CHARS: usize = 250;

/// A channel or a DM. In JSON:
///
/// ```json
/// { "id": "c1", "kind": "channel", "name": "sales", "topic": "Deals this quarter",
///   "access": "public", "members": ["u1", "u2"], "createdBy": "u1",
///   "createdAt": 1792000000000, "archivedAt": null }
/// { "id": "c2", "kind": "direct", "name": null, "topic": null, "access": null,
///   "members": ["u1", "u3"], "createdBy": "u3", "createdAt": 1792000000000, "archivedAt": null }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: ConversationId,
    pub kind: ConversationKind,
    /// A channel's name, without its `#` (name.rs, `make_channel_name`); `None` for a DM.
    pub name: Option<String>,
    /// What a channel is for, 1 to [`MAX_TOPIC_CHARS`] characters; `None` for a DM, or a channel
    /// with none.
    pub topic: Option<String>,
    /// Who sees a channel; `None` for a DM, which only its members see.
    pub access: Option<ChannelAccess>,
    /// Its members' user ids, sorted. A public channel's are those who joined it: every member
    /// of the org reads it all the same.
    pub members: Vec<UserId>,
    /// The member who made the channel, or first opened the DM.
    pub created_by: UserId,
    pub created_at: i64,
    /// When it was archived: read still, written no more; `None` while it is open. A DM never is.
    pub archived_at: Option<i64>,
}
