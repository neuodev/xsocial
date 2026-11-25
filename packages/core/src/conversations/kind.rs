//! What a conversation is: a channel or a DM (docs/chat.md, §1).

use crate::text_enum;

/// What a conversation is, which decides who sees it and how it is found (docs/chat.md, §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationKind {
    /// Named (`#sales`), with a topic, public or private ([`ChannelAccess`]); joined and left.
    ///
    /// [`ChannelAccess`]: super::access::ChannelAccess
    Channel,
    /// Between a member and 0 to 9 others, with no name, found by its members (direct.rs); its
    /// members are fixed, and none leaves it.
    Direct,
}

text_enum!(ConversationKind {
    Channel => "channel",
    Direct => "direct",
});
