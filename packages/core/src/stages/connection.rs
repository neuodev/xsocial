//! How a lead stands to a member's LinkedIn account, as the lead's profile showed it
//! (docs/warm.md, §5): the page is the truth, so a reading always replaces what was stored.

use crate::text_enum;

/// How a lead stands to one member's LinkedIn account, as a page last showed it. Stored on the
/// API (`connections.state`) and sent as kebab-case text: "connected", "invited",
/// "not-connected".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// A 1st-degree connection: "· 1st" beside the lead's name.
    Connected,
    /// The member's invitation to connect is pending: the profile offers "Pending".
    Invited,
    /// Neither: a 2nd or 3rd degree, whether the profile offers "Connect" or only "Follow".
    NotConnected,
}

text_enum!(ConnectionState {
    Connected => "connected",
    Invited => "invited",
    NotConnected => "not-connected",
});

/// Where a reading of a connection came from. Stored on the API (`connections.source`) and sent
/// as kebab-case text: "page", "manual", "claude".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionSource {
    /// The Chrome extension read it from the lead's profile, as the member opened it.
    Page,
    /// The member set it by hand, in the window or the side panel.
    Manual,
    /// Claude recorded it, when the member said so in a chat ("I connected with Sara").
    Claude,
}

text_enum!(ConnectionSource {
    Page => "page",
    Manual => "manual",
    Claude => "claude",
});
