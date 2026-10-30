//! How far the differ is with the diff it builds (docs/pulls.md, §6.1), for the pull request's
//! page to show while Claude works, a build taking minutes: the pass it is on ("Ordering the
//! files", "Placing files 1 of 2", "Ordering Schema") and how many of the diff's patches Claude
//! has read so far, from the tools it calls as Claude Code streams them.
//!
//! ```json
//! { "diff": "d1", "step": "Ordering the files", "read": 23, "patches": 57 }
//! ```
//!
//! Only this desktop knows it: the window gets each change as it happens (an event) and the
//! latest when it opens (`diff_progress`); the API only knows who builds it.

use std::collections::HashSet;
use std::sync::Mutex;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

/// Where a build stands: the diff, the step under way, and how many of its patches Claude read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub diff: String,
    /// The pass under way, in words: "Ordering the files", "Placing files 2 of 3", "Ordering UI".
    pub step: String,
    /// How many of the diff's patches Claude has read, and how many it has.
    pub read: usize,
    pub patches: usize,
}

/// The patch files `message` reads, one Claude Code streamed: each `Read` it calls on a file of
/// the working folder's `patches/`. None for any other message or tool.
///
///   assistant, tool_use Read { file_path: "/…/d1/patches/0007.diff" } → ["patches/0007.diff"]
///   assistant, tool_use Grep { pattern: "x" }                         → []
///   assistant, text "Reading the migrations."                         → []
pub fn patches_read(message: &Value) -> Vec<String> {
    if message["type"] != "assistant" {
        return Vec::new();
    }
    message["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "tool_use" && block["name"] == "Read")
        .filter_map(|block| block["input"]["file_path"].as_str())
        .filter_map(|path| path.find("patches/").map(|at| path[at..].to_string()))
        .collect()
}

/// Keeps a build's progress as it goes, telling `send` each change: the step set by the build
/// (build.rs), each patch read counted once by Claude's asker as it streams.
pub struct Tracker<'a> {
    diff: String,
    patches: usize,
    state: Mutex<State>,
    send: &'a (dyn Fn(Progress) + Send + Sync),
}

/// What a tracker has seen: the step under way, and the patches read.
#[derive(Default)]
struct State {
    step: String,
    read: HashSet<String>,
}

impl<'a> Tracker<'a> {
    /// A tracker of diff `diff`, of `patches` patches, telling `send` each change.
    pub fn new(diff: &str, patches: usize, send: &'a (dyn Fn(Progress) + Send + Sync)) -> Self {
        Self {
            diff: diff.to_string(),
            patches,
            state: Mutex::new(State::default()),
            send,
        }
    }

    /// Sets the step under way, and says so.
    pub fn step(&self, step: impl Into<String>) {
        let progress = {
            let mut state = self.lock();
            state.step = step.into();
            self.progress(&state)
        };
        (self.send)(progress);
    }

    /// Counts the patches `message` reads, saying so when one is new.
    pub fn saw(&self, message: &Value) {
        let read = patches_read(message);
        if read.is_empty() {
            return;
        }
        let progress = {
            let mut state = self.lock();
            let before = state.read.len();
            state.read.extend(read);
            if state.read.len() == before {
                return;
            }
            self.progress(&state)
        };
        (self.send)(progress);
    }

    // The state, even if a sender panicked while holding it: progress is only shown, never kept.
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // The progress as `state` has it.
    fn progress(&self, state: &State) -> Progress {
        Progress {
            diff: self.diff.clone(),
            step: state.step.clone(),
            read: state.read.len(),
            patches: self.patches,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn said(block: Value) -> Value {
        json!({ "type": "assistant", "message": { "content": [block] } })
    }

    fn read(path: &str) -> Value {
        said(json!({ "type": "tool_use", "name": "Read", "input": { "file_path": path } }))
    }

    #[test]
    fn finds_the_patches_claude_reads_and_nothing_else() {
        assert_eq!(
            patches_read(&read("/tmp/diffs/d1/patches/0007.diff")),
            ["patches/0007.diff"]
        );
        assert!(patches_read(&read("/tmp/notes.md")).is_empty());
        let grep = said(json!({ "type": "tool_use", "name": "Grep", "input": { "pattern": "x" } }));
        assert!(patches_read(&grep).is_empty());
        assert!(patches_read(&said(json!({ "type": "text", "text": "Hi" }))).is_empty());
        assert!(patches_read(&json!({ "type": "result" })).is_empty());
    }

    #[test]
    fn counts_each_patch_once_and_says_each_change() {
        let sent = Mutex::new(Vec::new());
        let send = |progress: Progress| sent.lock().unwrap().push(progress);
        let tracker = Tracker::new("d1", 3, &send);

        tracker.step("Ordering the files");
        tracker.saw(&read("/x/patches/0000.diff"));
        tracker.saw(&read("/x/patches/0000.diff"));
        tracker.saw(&read("/x/patches/0002.diff"));

        let sent = sent.lock().unwrap();
        let counts: Vec<usize> = sent.iter().map(|progress| progress.read).collect();
        assert_eq!(counts, [0, 1, 2], "the second read of 0000 says nothing");
        assert_eq!(sent.last().unwrap().step, "Ordering the files");
        assert_eq!(sent.last().unwrap().patches, 3);
    }
}
