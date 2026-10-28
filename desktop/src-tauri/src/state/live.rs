//! The actions of live editing (core's `live`, src/live.rs): the window's editors say what they
//! open, write and point at, and read who has what open. Each lives once, here, on `AppState`;
//! the window's commands (commands/live.rs) are thin wrappers over them. Not MCP tools: Claude
//! writes an item through its routes, never keystroke by keystroke, and has no cursor or
//! avatar; the room's keeper takes what it wrote into everyone's copy.

use xsocial_core::live::{Presence, Said};

use super::{AppState, Error};

impl AppState {
    /// Sends what the window's editor said (opening or closing an item, an update, its cursor)
    /// to the org's other desktops, through its object. Refused only once the app is going.
    pub fn say(&self, said: &Said) -> Result<(), Error> {
        self.live.say(said).map_err(Error)
    }

    /// Who has what open in the org, the user included (the window leaves them out); no one
    /// while the app's socket to the org is away.
    pub fn presences(&self) -> Vec<Presence> {
        self.live.presences()
    }
}
