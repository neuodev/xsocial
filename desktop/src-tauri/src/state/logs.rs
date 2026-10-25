//! What went wrong on this device (src/logs.rs), read and exported to share: each action once,
//! here, on `AppState`; the window's command (commands.rs, `export_logs`) and the MCP tool
//! (mcp.rs, `get_logs`) are thin wrappers over them.

use std::path::Path;

use super::{AppState, Error};
use crate::logs::{self, Entry};

/// The most entries one read gives, the newest: about 30 KB of JSON, which Claude reads in one
/// answer.
pub const MOST_LOGS: usize = 100;

impl AppState {
    /// The latest `most` entries of the log, the newest first, `most` kept from 1 to MOST_LOGS.
    pub fn logs(&self, most: usize) -> Result<Vec<Entry>, Error> {
        logs::latest(most.clamp(1, MOST_LOGS))
            .map_err(|error| Error(format!("could not read the log: {error}")))
    }

    /// Writes the whole log, the last week of it, to `to`, to share; how many entries it holds.
    pub fn export_logs(&self, to: &Path) -> Result<usize, Error> {
        logs::export(to).map_err(|error| Error(format!("could not save the log: {error}")))
    }
}
