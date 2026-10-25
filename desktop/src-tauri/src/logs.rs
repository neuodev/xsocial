//! The app's log: what went wrong, kept on this device so it can be read after the fact, and
//! exported to share (Settings, Logs). One JSON object a line, in `logs.jsonl` in the app's data
//! folder, which is the computer user's own:
//!
//! ```text
//! {"at":1792944643000,"level":"error","event":"api-failed","message":"The server's answer was
//!  cut short (error decoding response body: operation timed out)","context":{"method":"GET",
//!  "path":"/v1/orgs/c5fb…/tags","ms":20004}}
//! ```
//!
//! Kept a week, and at most 20,000 entries, whichever is reached first, as the extension keeps
//! its own (extension/src/log.ts): pruned when the app starts, and again every 1,000 entries
//! while it runs. Recording never fails the work it reports on: a log that can't be written is
//! left out. Never a session token or a request's body: only what failed, where, and why.
//!
//! One log for the whole app, opened once at the start ([`open`]), so whatever fails anywhere
//! records with [`record`] and no handle passed down; before it is opened (tests), recording
//! does nothing.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db;

/// The log's file, in the app's data folder.
pub const FILE: &str = "logs.jsonl";

/// How long an entry is kept: a week, in milliseconds.
const KEEP_FOR: i64 = 7 * 24 * 60 * 60 * 1000;

/// How many entries are kept at most, the newest.
const KEEP_AT_MOST: usize = 20_000;

/// How many entries are written between two prunings while the app runs.
const PRUNE_EVERY: usize = 1_000;

/// How bad it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// One thing that happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// When, in milliseconds.
    pub at: i64,
    pub level: Level,
    /// What, in kebab case: "api-failed".
    pub event: String,
    /// What the user was told, or would be.
    pub message: String,
    /// Where and how: an object, `{}` for nothing more.
    pub context: Value,
}

/// The log, once opened.
static LOG: OnceLock<Log> = OnceLock::new();

struct Log {
    file: PathBuf,
    /// Held while the file is written, so two entries never interleave, nor a pruning with them.
    writing: Mutex<()>,
    /// Entries written since the last pruning.
    written: AtomicUsize,
}

/// Opens the log in `dir`, pruned first; a second call keeps the first's. Fails only if the file
/// can't be pruned, which the app reports and starts without.
pub fn open(dir: &Path) -> io::Result<()> {
    let log = Log {
        file: dir.join(FILE),
        writing: Mutex::new(()),
        written: AtomicUsize::new(0),
    };
    log.prune(db::now())?;
    let _ = LOG.set(log);
    Ok(())
}

/// Records `level` `event`: `message`, with `context`, now; nothing before the log is opened, or
/// if it can't be written.
///
///   record(Level::Error, "api-failed", "The server's answer was cut short (…)",
///          json!({ "method": "GET", "path": "/v1/orgs/c5fb…/tags", "ms": 20004 }))
pub fn record(level: Level, event: &str, message: &str, context: Value) {
    let Some(log) = LOG.get() else { return };
    let entry = Entry {
        at: db::now(),
        level,
        event: event.to_string(),
        message: message.to_string(),
        context,
    };
    let _ = log.append(&entry);
}

/// The causes of `error`, from the outermost in, each once, after colons: reqwest's
/// "error decoding response body" over hyper's "operation timed out" reads
/// "error decoding response body: operation timed out". What a message alone leaves out.
pub fn cause(error: &(dyn std::error::Error + 'static)) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut next = Some(error);
    while let Some(error) = next {
        // A cause that repeats the one before it, or is part of it, says nothing new.
        let text = error.to_string();
        if !said.iter().any(|before| before.contains(&text)) {
            said.push(text);
        }
        next = error.source();
    }
    said.join(": ")
}

impl Log {
    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        // A writer that panicked left the file whole (each line is one write), so carry on.
        self.writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Appends `entry` as one line, and prunes every PRUNE_EVERY entries.
    fn append(&self, entry: &Entry) -> io::Result<()> {
        let mut line = serde_json::to_string(entry).map_err(io::Error::other)?;
        line.push('\n');
        {
            let _writing = self.lock();
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file)?
                .write_all(line.as_bytes())?;
        }
        if self.written.fetch_add(1, Ordering::Relaxed) + 1 >= PRUNE_EVERY {
            self.written.store(0, Ordering::Relaxed);
            self.prune(entry.at)?;
        }
        Ok(())
    }

    /// Rewrites the file with only the entries [`kept`] at `now`; nothing to do without a file.
    fn prune(&self, now: i64) -> io::Result<()> {
        let _writing = self.lock();
        if !self.file.exists() {
            return Ok(());
        }
        let kept = kept(self.read()?, now);
        let mut text = String::new();
        for entry in &kept {
            text.push_str(&serde_json::to_string(entry).map_err(io::Error::other)?);
            text.push('\n');
        }
        // Written beside it, then moved over it, so a crash midway never leaves half a log.
        let fresh = self.file.with_extension("jsonl.tmp");
        fs::write(&fresh, text)?;
        fs::rename(&fresh, &self.file)
    }

    /// The file's entries, in order; none without a file.
    fn read(&self) -> io::Result<Vec<Entry>> {
        match fs::read_to_string(&self.file) {
            Ok(text) => Ok(parse(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }
}

/// The entries of a log's text, one a line; a line that isn't one (cut short by a crash) is
/// skipped.
fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// What is kept of `entries`, oldest first, at `now`: those of the last week, and of those the
/// newest KEEP_AT_MOST.
///
/// | entries                                  | kept                      |
/// | ---------------------------------------- | ------------------------- |
/// | at now − 8 days, now − 1 day, now        | the last two              |
/// | 20,005 within the week                   | the newest 20,000         |
fn kept(entries: Vec<Entry>, now: i64) -> Vec<Entry> {
    let recent: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| entry.at >= now - KEEP_FOR)
        .collect();
    // 20,005 recent ones → skip the oldest 5.
    let over = recent.len().saturating_sub(KEEP_AT_MOST);
    recent.into_iter().skip(over).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn entry(at: i64) -> Entry {
        Entry {
            at,
            level: Level::Error,
            event: "api-failed".into(),
            message: "cut short".into(),
            context: json!({}),
        }
    }

    #[test]
    fn keeps_the_last_week() {
        let now = 100 * DAY;
        let kept = kept(
            vec![entry(now - 8 * DAY), entry(now - DAY), entry(now)],
            now,
        );
        assert_eq!(kept, vec![entry(now - DAY), entry(now)]);
    }

    #[test]
    fn keeps_the_newest_twenty_thousand() {
        let now = 100 * DAY;
        let entries: Vec<Entry> = (0..20_005).map(|n| entry(now - 20_005 + n)).collect();
        let kept = kept(entries, now);
        assert_eq!(kept.len(), 20_000);
        assert_eq!(kept.first(), Some(&entry(now - 20_000)));
    }

    #[test]
    fn reads_an_entry_a_line_skipping_a_broken_one() {
        let line = serde_json::to_string(&entry(5)).expect("an entry is JSON");
        let text = format!("{line}\n{{\"at\":6,\"lev\n{line}\n");
        assert_eq!(parse(&text), vec![entry(5), entry(5)]);
        assert_eq!(
            line,
            r#"{"at":5,"level":"error","event":"api-failed","message":"cut short","context":{}}"#
        );
    }

    /// An error and its causes, as reqwest and hyper nest them.
    #[derive(Debug)]
    struct Nested(&'static str, Option<Box<Nested>>);

    impl std::fmt::Display for Nested {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Nested {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1
                .as_deref()
                .map(|cause| cause as &(dyn std::error::Error + 'static))
        }
    }

    #[test]
    fn says_every_cause_once() {
        let error = Nested(
            "error decoding response body",
            Some(Box::new(Nested(
                "operation timed out",
                Some(Box::new(Nested("timed out", None))),
            ))),
        );
        assert_eq!(
            cause(&error),
            "error decoding response body: operation timed out"
        );
    }
}
