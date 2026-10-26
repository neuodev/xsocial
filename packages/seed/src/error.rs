//! Why a command failed, in words for whoever ran it: the seed is a tool run by hand, so every
//! failure ends it with its message (main.rs), never a panic.

use std::fmt;

/// What went wrong: "wrangler failed: …", "data/leads.json can't be read: …".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// `what` failed with `error`: `failed("data/leads.json can't be written", error)` →
/// "data/leads.json can't be written: Permission denied (os error 13)".
pub fn failed(what: impl fmt::Display, error: impl fmt::Display) -> Error {
    Error(format!("{what}: {error}"))
}
