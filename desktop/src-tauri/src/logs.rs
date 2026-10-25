//! The app's log: what it did and what went wrong, kept on this device so it can be read after
//! the fact, and exported to share (Settings, Logs). One JSON object a line, in `logs.jsonl` in
//! the app's data folder, which is the computer user's own:
//!
//! ```text
//! {"at":1792944643000,"level":"info","event":"api-answered","message":"GET /v1/orgs/c5fb…/tags
//!  200","context":{"method":"GET","path":"/v1/orgs/c5fb…/tags","ms":57,"status":200,
//!  "bytes":1834}}
//! {"at":1792944663000,"level":"error","event":"api-failed","message":"The server's answer was
//!  cut short (error decoding response body: operation timed out)","context":{"method":"GET",
//!  "path":"/v1/orgs/c5fb…/tags","ms":20004}}
//! ```
//!
//! Its events: every call to the API, answered or not (cloud.rs, `noted`); the org's changes
//! connection, and each change it heard (changes.rs); the app starting; signing in and out and
//! switching org (state.rs); each run (monitor.rs); each MCP tool call (mcp.rs); each update
//! found and installed (updates.rs).
//!
//! Rotated, so it never outgrows its use: kept a week, at most 50,000 entries and at most 15 MB,
//! the newest kept when any limit is reached; each message at most 2,000 characters. Pruned when
//! the app starts, and while it runs (it lives in the menu bar for weeks): every 5,000 entries,
//! once a day has passed since the last pruning, and as soon as the file passes 15 MB, so it
//! stays within a day and an entry of its limits. Read or exported, only what is kept shows,
//! whenever it was last pruned.
//!
//! Recording never fails the work it reports on: a log that can't be written is left out. Never a
//! session token or a request's body: only what was done, where, how long it took, and why it
//! failed.
//!
//! One log for the whole app, opened once at the start ([`open`]), so whatever fails anywhere
//! records with [`record`] and no handle passed down; before it is opened (tests), recording
//! does nothing.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db;

/// The log's file, in the app's data folder.
pub const FILE: &str = "logs.jsonl";

/// How long an entry is kept: a week, in milliseconds.
const KEEP_FOR: i64 = 7 * 24 * 60 * 60 * 1000;

/// How many entries are kept at most, the newest: a week of a call every 12 seconds, around the
/// clock (7 × 24 × 3,600 / 12 = 50,400).
const KEEP_AT_MOST: usize = 50_000;

/// How many bytes the file keeps at most, the newest entries: 15 MB, about 65,000 answered calls
/// of some 240 bytes, or 6,000 long refusals of 2,000 characters (2,500 bytes).
const KEEP_BYTES: u64 = 15 * 1024 * 1024;

/// The longest message kept, in characters; past it, cut, with "…".
const MAX_MESSAGE: usize = 2_000;

/// How many entries are written between two prunings while the app runs: each reads the whole
/// file (15 MB at most), so not too often.
const PRUNE_EVERY: usize = 5_000;

/// How long the app runs between two prunings at most, written to or not: a day, in milliseconds.
const PRUNE_AFTER: i64 = 24 * 60 * 60 * 1000;

/// How bad it was, the least first: Info < Warn < Error, as they are declared.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// One thing that happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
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
    /// When it was last pruned, in milliseconds; 0 before the first.
    pruned_at: AtomicI64,
}

/// Opens the log in `dir`, pruned first, a pruning cut short by a crash cleared away; a second
/// call keeps the first's. Fails only if the file can't be pruned, which the app reports and
/// starts without.
pub fn open(dir: &Path) -> io::Result<()> {
    let log = Log::at(dir);
    let _ = fs::remove_file(log.fresh());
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
        message: clipped(message),
        context,
    };
    let _ = log.append(&entry);
}

/// A message as kept: whole up to MAX_MESSAGE characters; past it, its first MAX_MESSAGE and "…".
///
///   "cut short (…)" → as it is; a 5,000-character HTML page → its first 2,000 characters, "…"
fn clipped(message: &str) -> String {
    if message.chars().count() <= MAX_MESSAGE {
        return message.to_string();
    }
    let mut kept: String = message.chars().take(MAX_MESSAGE).collect();
    kept.push('…');
    kept
}

/// The latest `most` entries at `at_least` (Warn: warnings and errors), the newest first, for
/// Claude to read what happened; none before the log is opened, or while nothing has been
/// recorded.
pub fn latest(most: usize, at_least: Level) -> io::Result<Vec<Entry>> {
    LOG.get()
        .map_or(Ok(Vec::new()), |log| log.latest(most, at_least))
}

/// Writes every entry to `to`, to share, as [`Log::export`]; an empty file before the log is
/// opened.
pub fn export(to: &Path) -> io::Result<usize> {
    match LOG.get() {
        Some(log) => log.export(to),
        None => fs::write(to, "").map(|()| 0),
    }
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
    /// The log kept in `dir`, its file `logs.jsonl` there.
    fn at(dir: &Path) -> Self {
        Log {
            file: dir.join(FILE),
            writing: Mutex::new(()),
            written: AtomicUsize::new(0),
            pruned_at: AtomicI64::new(0),
        }
    }

    /// Where a pruning writes the file anew before moving it over the log: `logs.jsonl.tmp`.
    fn fresh(&self) -> PathBuf {
        self.file.with_extension("jsonl.tmp")
    }

    /// Its entries, oldest first, as many as it keeps now ([`kept`]), however long since it was
    /// pruned; read while no entry is half written nor the file pruned.
    fn entries(&self) -> io::Result<Vec<Entry>> {
        let _writing = self.lock();
        Ok(kept(self.read()?, db::now()))
    }

    /// Its latest `most` entries at `at_least`, the newest first.
    ///
    ///   entries at 1, 2, 3; most 2, at least Info → [3, 2]
    ///   1 error, 2 info, 3 warn; most 2, at least Warn → [3, 1]
    fn latest(&self, most: usize, at_least: Level) -> io::Result<Vec<Entry>> {
        Ok(self
            .entries()?
            .into_iter()
            .rev()
            .filter(|entry| entry.level >= at_least)
            .take(most)
            .collect())
    }

    /// Writes every entry to `to`, one JSON object a line as the log keeps them, and says how
    /// many: the file to share. One already there is replaced (the save dialog asked first).
    fn export(&self, to: &Path) -> io::Result<usize> {
        let entries = self.entries()?;
        let mut text = String::new();
        for entry in &entries {
            text.push_str(&serde_json::to_string(entry).map_err(io::Error::other)?);
            text.push('\n');
        }
        fs::write(to, text)?;
        Ok(entries.len())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        // A writer that panicked left the file whole (each line is one write), so carry on.
        self.writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Appends `entry` as one line, then prunes when it is due ([`due`]): after PRUNE_EVERY
    /// entries, a day after the last pruning, or once the file passes KEEP_BYTES.
    fn append(&self, entry: &Entry) -> io::Result<()> {
        let mut line = serde_json::to_string(entry).map_err(io::Error::other)?;
        line.push('\n');
        let bytes = {
            let _writing = self.lock();
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file)?;
            file.write_all(line.as_bytes())?;
            file.metadata()?.len()
        };
        let written = self.written.fetch_add(1, Ordering::Relaxed) + 1;
        let since = entry.at - self.pruned_at.load(Ordering::Relaxed);
        if due(written, since, bytes) {
            self.prune(entry.at)?;
        }
        Ok(())
    }

    /// Rewrites the file with only the entries [`kept`] at `now`, and starts counting afresh to
    /// the next pruning; nothing to rewrite without a file.
    fn prune(&self, now: i64) -> io::Result<()> {
        let _writing = self.lock();
        self.written.store(0, Ordering::Relaxed);
        self.pruned_at.store(now, Ordering::Relaxed);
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
        fs::write(self.fresh(), text)?;
        fs::rename(self.fresh(), &self.file)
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

/// Whether the log is due a pruning after an entry: PRUNE_EVERY written since the last, a day
/// passed since it (`since`, in milliseconds), or the file past KEEP_BYTES (`bytes`).
///
/// | written | since     | bytes   | due |
/// | ------- | --------- | ------- | --- |
/// | 12      | 3 hours   | 40 KB   | no  |
/// | 5,000   | 3 hours   | 1.2 MB  | yes |
/// | 12      | 25 hours  | 40 KB   | yes |
/// | 12      | 3 hours   | 15.1 MB | yes |
fn due(written: usize, since: i64, bytes: u64) -> bool {
    written >= PRUNE_EVERY || since >= PRUNE_AFTER || bytes > KEEP_BYTES
}

/// What is kept of `entries`, oldest first, at `now`: those of the last week; of those the newest
/// KEEP_AT_MOST; and of those the newest that fit in KEEP_BYTES, as lines of the file.
///
/// | entries                                  | kept                      |
/// | ---------------------------------------- | ------------------------- |
/// | at now − 8 days, now − 1 day, now        | the last two              |
/// | 50,005 within the week                   | the newest 50,000         |
/// | 8,000 of 2,500 bytes each (20 MB)        | the newest 6,291 (15 MB)  |
fn kept(entries: Vec<Entry>, now: i64) -> Vec<Entry> {
    let recent: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| entry.at >= now - KEEP_FOR)
        .collect();
    // 50,005 recent ones → skip the oldest 5.
    let over = recent.len().saturating_sub(KEEP_AT_MOST);
    let newest: Vec<Entry> = recent.into_iter().skip(over).collect();
    within_bytes(newest)
}

/// The newest of `entries` (oldest first) whose lines add up to KEEP_BYTES at most, each its JSON
/// and a line break: counted back from the newest, stopping at the first that would go past.
fn within_bytes(entries: Vec<Entry>) -> Vec<Entry> {
    let mut bytes: u64 = 0;
    let fit = entries
        .iter()
        .rev()
        .take_while(|entry| {
            let line = serde_json::to_string(entry).map_or(0, |json| json.len() + 1);
            bytes += line as u64;
            bytes <= KEEP_BYTES
        })
        .count();
    let over = entries.len() - fit;
    entries.into_iter().skip(over).collect()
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
    fn keeps_the_newest_fifty_thousand() {
        let now = 100 * DAY;
        let entries: Vec<Entry> = (0..50_005).map(|n| entry(now - 50_005 + n)).collect();
        let kept = kept(entries, now);
        assert_eq!(kept.len(), 50_000);
        assert_eq!(kept.first(), Some(&entry(now - 50_000)));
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

    // A log of three entries, in a folder of its own: read back newest first, and exported whole
    // as the lines it keeps.
    #[test]
    fn reads_the_latest_and_exports_every_entry() {
        let dir = std::env::temp_dir().join(format!("xsocial-logs-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let log = Log::at(&dir);
        let now = db::now();
        for at in [now - 3, now - 2, now - 1] {
            log.append(&entry(at)).unwrap();
        }

        let latest: Vec<i64> = log
            .latest(2, Level::Info)
            .unwrap()
            .iter()
            .map(|one| one.at)
            .collect();
        let to = dir.join("shared.jsonl");
        let exported = log.export(&to).unwrap();

        assert_eq!(latest, [now - 1, now - 2]);
        assert_eq!(exported, 3);
        assert_eq!(
            parse(&fs::read_to_string(&to).unwrap()),
            log.entries().unwrap()
        );
        assert!(
            Log::at(&dir.join("none")).entries().unwrap().is_empty(),
            "no file yet"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    // An error, an answered call and a warning: the latest two at warn and above are the warning
    // and the error, the answered call left out.
    #[test]
    fn reads_only_the_entries_at_a_level_or_worse() {
        let dir = std::env::temp_dir().join(format!("xsocial-logs-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let log = Log::at(&dir);
        let now = db::now();
        let at = |at: i64, level: Level| Entry { level, ..entry(at) };
        for one in [
            at(now - 3, Level::Error),
            at(now - 2, Level::Info),
            at(now - 1, Level::Warn),
        ] {
            log.append(&one).unwrap();
        }

        let worse: Vec<i64> = log
            .latest(2, Level::Warn)
            .unwrap()
            .iter()
            .map(|one| one.at)
            .collect();

        assert_eq!(worse, [now - 1, now - 3]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prunes_after_five_thousand_entries_a_day_or_fifteen_megabytes() {
        let hours = |count: i64| count * 60 * 60 * 1000;
        assert!(!due(12, hours(3), 40_000));
        assert!(due(5_000, hours(3), 1_200_000));
        assert!(due(12, hours(25), 40_000));
        assert!(due(12, hours(3), KEEP_BYTES + 1));
    }

    #[test]
    fn keeps_the_newest_that_fit_in_fifteen_megabytes() {
        let now = 100 * DAY;
        let long = |at: i64| Entry {
            message: "x".repeat(MAX_MESSAGE),
            ..entry(at)
        };
        let entries: Vec<Entry> = (0..8_000).map(|n| long(now - 8_000 + n)).collect();
        let line = serde_json::to_string(&long(now)).unwrap().len() as u64 + 1;

        let kept = kept(entries, now);

        assert_eq!(kept.len() as u64, KEEP_BYTES / line);
        assert_eq!(kept.last().map(|one| one.at), Some(now - 1), "the newest");
    }

    #[test]
    fn cuts_a_long_message() {
        assert_eq!(clipped("cut short"), "cut short");
        let clipped = clipped(&"x".repeat(5_000));
        assert_eq!(clipped.chars().count(), MAX_MESSAGE + 1);
        assert!(clipped.ends_with('…'));
    }

    // Read before its next pruning, a log shows only the last week: a week-old entry still in
    // the file (the app ran on with nothing to record) is left out.
    #[test]
    fn reads_only_the_last_week_before_it_is_pruned() {
        let dir = std::env::temp_dir().join(format!("xsocial-logs-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let log = Log::at(&dir);
        let now = db::now();
        let lines = [entry(now - 8 * DAY), entry(now - DAY)]
            .iter()
            .map(|one| serde_json::to_string(one).unwrap() + "\n")
            .collect::<String>();
        fs::write(dir.join(FILE), lines).unwrap();

        assert_eq!(log.entries().unwrap(), [entry(now - DAY)]);
        fs::remove_dir_all(dir).unwrap();
    }
}
