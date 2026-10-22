//! An engagement: something done on LinkedIn on a lead's activity (a reaction, a repost or a
//! comment), by the app or by the user.

use crate::text_enum;

/// Where the app learned of an engagement: it made it, or the user did and something told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Made by the app, through Publora, as one of its schedules.
    Schedule,
    /// Made by the user on LinkedIn, as the Chrome extension saw it in LinkedIn's own requests.
    Extension,
    /// Made by the user on LinkedIn, as Claude recorded it through MCP (`record_by_hand`).
    Claude,
    /// Made by the user on LinkedIn, as they marked it done themselves in the window or panel.
    Manual,
}

text_enum!(Source {
    Schedule => "schedule",
    Extension => "extension",
    Claude => "claude",
    Manual => "manual",
});
