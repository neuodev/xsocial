//! Why Claude did not answer, as the user reads it.

use std::fmt;
use std::io;

use super::watch::Expiry;

/// Why Claude did not answer.
#[derive(Debug)]
pub enum Error {
    /// No `claude` command in any of the paths tried (`install::claude_paths_to_try`).
    NotInstalled,
    /// `claude` could not be started or talked to.
    Launch(io::Error),
    /// It was stopped: it went quiet, a tool hung, or it worked too long (`watch`).
    Stopped(Expiry),
    /// Claude Code ran but reported an error, in its own words, e.g. "Not logged in · Please
    /// run /login".
    Failed(String),
    /// It answered something we cannot read: not Claude Code's JSON, or no structured answer.
    Unreadable(String),
}

impl fmt::Display for Error {
    /// Shown to the user, so it says what to do about it, and calls Claude Code what the window
    /// calls it: Xsocial's AI engine.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "The AI engine is not installed: see Settings"),
            Self::Launch(error) => write!(f, "The AI engine could not start: {error}"),
            Self::Stopped(expiry) => write!(f, "{expiry}"),
            Self::Failed(reason) => write!(f, "The AI engine failed: {reason}"),
            Self::Unreadable(reason) => {
                write!(f, "The AI engine's answer was unreadable: {reason}")
            }
        }
    }
}

/// `error`, said better by what `claude` wrote to stderr, when it had nothing readable to say.
/// Claude Code reports its own errors as JSON on stdout; stderr only says more when it did not
/// get that far (a crash, a bad option), and then says it better than "unreadable".
///
/// | error          | stderr                      | becomes                          |
/// | -------------- | --------------------------- | -------------------------------- |
/// | `Unreadable`   | `error: unknown option '…'` | `Failed("error: unknown option '…'")` |
/// | `Unreadable`   | empty                       | `Unreadable`, as it was          |
/// | any other      | anything                    | as it was                        |
pub(super) fn explained_by_stderr(error: Error, stderr: &[u8]) -> Error {
    match error {
        Error::Unreadable(_) if !stderr.is_empty() => {
            Error::Failed(String::from_utf8_lossy(stderr).trim().to_string())
        }
        error => error,
    }
}
