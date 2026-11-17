//! What Claude may read while it answers, the material about the user (src/knowledge.rs), and
//! the arguments that let it: the tools that read, and the folders they reach.

use std::path::{Path, PathBuf};

/// What Claude may read while it answers: the material about the user (src/knowledge.rs).
pub struct Reading<'a> {
    /// The folder Claude runs in, which it may read: the app's knowledge folder. Always the
    /// same, since Claude Code keeps a chat's session under the folder it started in.
    pub workspace: &'a Path,
    /// The user's own folders, which it may read too.
    pub folders: &'a [PathBuf],
    /// Whether it gets the tools that read; false when there is nothing to read, which saves
    /// it looking.
    pub tools: bool,
}

/// The tools that read files, and nothing else: no Bash, no Write, no Edit, no web.
const READ_TOOLS: &str = "Read,Grep,Glob";

/// Those, and Bash, to run a skill's scripts: only ever with its sandbox (src/skills/sandbox.rs).
const READ_AND_RUN_TOOLS: &str = "Read,Grep,Glob,Bash";

impl Reading<'_> {
    /// The tools Claude gets: the three that read, or none. E.g. `["Read", "Grep", "Glob"]`.
    pub fn tool_names(&self) -> Vec<&'static str> {
        if !self.tools {
            return Vec::new();
        }
        READ_TOOLS.split(',').collect()
    }

    /// The arguments that give Claude these tools and folders, and Bash too when it `runs`
    /// (sandboxed: `chat::turn_arguments`), whether or not there is anything else to read.
    ///
    /// | tools | runs | --tools              |
    /// | ----- | ---- | -------------------- |
    /// | no    | no   | ""                   |
    /// | yes   | no   | "Read,Grep,Glob"     |
    /// | any   | yes  | "Read,Grep,Glob,Bash"|
    pub(super) fn reading_arguments(&self, runs: bool) -> Vec<String> {
        let tools = match (self.tools, runs) {
            (_, true) => READ_AND_RUN_TOOLS,
            (true, false) => READ_TOOLS,
            (false, false) => "",
        };
        let folders = self
            .folders
            .iter()
            .flat_map(|folder| ["--add-dir".to_string(), folder.display().to_string()]);
        ["--tools".to_string(), tools.to_string()]
            .into_iter()
            .chain(folders)
            .collect()
    }
}

/// Nothing to read, for the tests: no tools, and no folder besides the one it runs in.
#[cfg(test)]
pub(super) fn nothing_to_read<'a>() -> Reading<'a> {
    Reading {
        workspace: Path::new("/app/knowledge"),
        folders: &[],
        tools: false,
    }
}
