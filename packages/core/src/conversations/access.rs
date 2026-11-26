//! Who sees a channel (docs/chat.md, §2). A DM has none: only its members ever see it.

use crate::text_enum;

/// Who sees a channel, reads it and may join it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelAccess {
    /// Every member of the org sees it, reads it (joined or not) and may join it.
    Public,
    /// Only its members see it; one joins it by being added by one of them. An org's admins
    /// read none they aren't in.
    Private,
}

text_enum!(ChannelAccess {
    Public => "public",
    Private => "private",
});
