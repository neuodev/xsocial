//! Moving this device's local data to the cloud, once, after the update that brings the cloud
//! (docs/cloud.md, §5). From that update on, the app opens signed out, and once someone signs in
//! and works in an org, it shows nothing but the backup until it is done:
//!
//! 1. **Hold still.** Nothing new starts: no scheduled run, no proposal written, no part sent
//!    (the background work waits on `Presence::active`, which the hold turns off), and MCP
//!    refuses its tools. What is already under way finishes first: a run, a proposal Claude is
//!    writing, a part being sent, a chat being answered ([`Busy`]).
//! 2. **Copy.** The database is copied beside itself, `xsocial-backup-<date>.db`, consistently
//!    (`VACUUM INTO`, one read of the whole database). The import reads only the copy, and the
//!    original is never changed, so an older app can still open it.
//! 3. **Send.** Each table in turn (`Table::ALL`), in chunks in its own order, resuming after the
//!    last chunk the API recorded, then the settings.
//! 4. **Verify.** Each table's rows are checked against the API, which names those it lacks; they
//!    are sent again, and checked again.
//! 5. **Done.** The import is finished, the hold let go, and the app goes on as before.
//!
//! Where it stands is kept in `cloud.json`, beside the database ([`Marker`]): none before the
//! update's first start (when the session is forgotten once), then `needed`, `moving` (with the
//! copy it reads), and `moved`. An app that quits mid-way opens straight back into the backup,
//! reads the same copy, and resumes.
//!
//! The steps are pure where they can be: [`upload`] sends a [`copy::Copy`] to any
//! [`Destination`] (the API, through the account, or a test's own), reporting as it goes.

mod copy;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use xsocial_core::imports::{Settings, Table};

use crate::account::Presence;
use crate::cloud::{Import, Landing, Refused, Skipped};
use crate::db::Database;

pub use copy::Copy;

/// Where this device's move to the cloud stands, kept in this file beside the database.
const MARKER: &str = "cloud.json";

/// How often the backup looks again whether the work under way has finished.
const WAIT_EVERY: Duration = Duration::from_secs(1);

/// The most bytes of rows one chunk carries: the API reads a request's body whole.
const MAX_CHUNK_BYTES: usize = 8_000_000;

/// How many ids one check asks about: the API's most.
const CHECK_IDS: usize = 1000;

/// Where the move stands, as `cloud.json` keeps it:
///
/// ```json
/// { "stage": "moving", "copy": "/Users/jane/Library/…/xsocial-backup-2026-10-23.db" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub stage: Stage,
    /// The copy being sent, once made.
    pub copy: Option<PathBuf>,
}

/// A stage of the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    /// Not started: the backup waits for someone signed in, working in an org.
    Needed,
    /// Under way: the copy is made, and being sent.
    Moving,
    /// Done: the data is in the cloud.
    Moved,
}

/// What the backup is doing, as the window shows it, tagged by `state`:
///
/// ```text
/// {"state":"needed"}                                       waiting to start
/// {"state":"waiting","on":["run","writer"]}                letting what is under way finish
/// {"state":"copying"}                                      copying the database
/// {"state":"sending","table":"leads","sent":500,"total":1638}
/// {"state":"checking","table":"activities"}
/// {"state":"failed","reason":"Xsocial couldn't reach its server …"}   to try again
/// {"state":"done"}
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    Needed,
    Waiting { on: Vec<Busy> },
    Copying,
    Sending { table: Table, sent: u64, total: u64 },
    Checking { table: Table },
    Failed { reason: String },
    Done,
}

/// Work under way that the backup lets finish before it copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Busy {
    /// A run collecting the leads' activity.
    Run,
    /// Claude writing a proposal.
    Writer,
    /// Claude answering in a chat.
    Chat,
}

/// What came of one table: how many rows it has, how many were sent, how many the org had
/// already (merged into its own), and those not imported, with why.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub table: Table,
    pub total: u64,
    pub sent: u64,
    pub merged: u64,
    pub skipped: Vec<Skipped>,
}

/// Where the backup is and what came of each table so far, as the window shows it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    pub status: Status,
    pub tables: Vec<Outcome>,
}

/// Where the local data goes: the API's import routes, for the org this device works in, as the
/// signed-in user (remote/, `Remote`), or a test's own.
pub trait Destination {
    /// Starts this device's import, or resumes it.
    async fn start(&self) -> Result<Import, Refused>;
    /// Sends a chunk of `table`'s rows, after which it is up to `last`.
    async fn send(
        &self,
        import: &str,
        table: Table,
        last: &str,
        rows: &[Value],
    ) -> Result<Landing, Refused>;
    /// Which of `table`'s rows `ids` it lacks.
    async fn missing(
        &self,
        import: &str,
        table: Table,
        ids: &[String],
    ) -> Result<Vec<String>, Refused>;
    /// Fills from the local settings what is not set yet.
    async fn settings(&self, import: &str, settings: &Settings) -> Result<(), Refused>;
    /// Every table is verified: the import is done.
    async fn finish(&self, import: &str) -> Result<(), Refused>;
}

/// The move to the cloud on this device: where it stands, holding the device still until it is
/// done, and running it.
pub struct Backup {
    /// The app's data folder, where the database, its copy and `cloud.json` are.
    dir: PathBuf,
    db: std::sync::Arc<Database>,
    presence: Presence,
    marker: Mutex<Marker>,
    report: Mutex<Report>,
    /// Whether a run of the backup is under way, so a second start does nothing.
    running: AtomicBool,
    /// Tells the window to fetch again.
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Backup {
    /// The backup of the data in `dir`. On the first start after the update, with no
    /// `cloud.json` yet, it is needed, and `first` is true: the caller forgets the session once,
    /// for the user to sign in. Until it is done, the device is held still (`presence`).
    pub fn open(
        dir: &Path,
        db: std::sync::Arc<Database>,
        presence: Presence,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<(Self, bool), String> {
        let path = dir.join(MARKER);
        let read = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Marker>(&text).ok());
        let first = read.is_none();
        let marker = read.unwrap_or(Marker {
            stage: Stage::Needed,
            copy: None,
        });
        write_marker(&path, &marker)?;
        presence.hold(marker.stage != Stage::Moved);
        let status = match marker.stage {
            Stage::Moved => Status::Done,
            Stage::Needed | Stage::Moving => Status::Needed,
        };
        let backup = Self {
            dir: dir.to_path_buf(),
            db,
            presence,
            marker: Mutex::new(marker),
            report: Mutex::new(Report {
                status,
                tables: Vec::new(),
            }),
            running: AtomicBool::new(false),
            changed: Box::new(changed),
        };
        Ok((backup, first))
    }

    /// Whether the data has still to move: until it has, the window shows only the backup.
    pub fn needed(&self) -> bool {
        self.marker().stage != Stage::Moved
    }

    /// Where the backup is, and what came of each table so far.
    pub fn report(&self) -> Report {
        lock(&self.report).clone()
    }

    /// Runs the backup, to the end or the first failure (which it reports, for the user to try
    /// again: a run resumes where the last stopped). `busy` names the work under way, waited
    /// for first. Does nothing while a run is under way, or once done.
    pub async fn run(&self, busy: impl Fn() -> Vec<Busy>, to: &impl Destination) {
        if !self.needed() || self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let outcome = self.steps(busy, to).await;
        if let Err(reason) = outcome {
            self.status(Status::Failed { reason });
        }
        self.running.store(false, Ordering::SeqCst);
    }

    async fn steps(
        &self,
        busy: impl Fn() -> Vec<Busy>,
        to: &impl Destination,
    ) -> Result<(), String> {
        self.presence.hold(true);
        loop {
            let on = busy();
            if on.is_empty() {
                break;
            }
            self.status(Status::Waiting { on });
            tokio::time::sleep(WAIT_EVERY).await;
        }
        let copy = self.copy()?;
        let copy = Copy::open(&copy, &self.dir.join(crate::knowledge::FOLDER))
            .map_err(|error| format!("the backup copy can't be read: {error}"))?;
        let settings = local_settings(&self.db)
            .map_err(|error| format!("the settings can't be read: {error}"))?;
        let report = |status: Status, tables: &[Outcome]| {
            *lock(&self.report) = Report {
                status,
                tables: tables.to_vec(),
            };
            (self.changed)();
        };
        upload(&copy, &settings, to, &report).await?;
        self.set_marker(Marker {
            stage: Stage::Moved,
            copy: self.marker().copy,
        })?;
        self.presence.hold(false);
        self.status(Status::Done);
        Ok(())
    }

    /// The copy to send: the one made before, if this run resumes one, or a new one beside the
    /// database, `xsocial-backup-<yyyy-mm-dd>.db` (`-2`, `-3`, … when that name is taken).
    fn copy(&self) -> Result<PathBuf, String> {
        if let Some(copy) = self.marker().copy.filter(|copy| copy.exists()) {
            return Ok(copy);
        }
        self.status(Status::Copying);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let path = (1..)
            .map(|n| match n {
                1 => self.dir.join(format!("xsocial-backup-{today}.db")),
                n => self.dir.join(format!("xsocial-backup-{today}-{n}.db")),
            })
            .find(|path| !path.exists())
            .unwrap_or_else(|| self.dir.join("xsocial-backup.db"));
        let target = path.to_string_lossy().to_string();
        self.db
            .connection()
            .execute("VACUUM INTO ?1", [&target])
            .map_err(|error| format!("the database can't be copied: {error}"))?;
        self.set_marker(Marker {
            stage: Stage::Moving,
            copy: Some(path.clone()),
        })?;
        Ok(path)
    }

    fn marker(&self) -> Marker {
        lock(&self.marker).clone()
    }

    fn set_marker(&self, marker: Marker) -> Result<(), String> {
        write_marker(&self.dir.join(MARKER), &marker)?;
        *lock(&self.marker) = marker;
        Ok(())
    }

    fn status(&self, status: Status) {
        lock(&self.report).status = status;
        (self.changed)();
    }
}

/// Sends `copy` and `settings` to `to`, as the module's documentation says (steps 3 to 5),
/// telling `report` where it is and what came of each table, and answers what came of each. Each
/// table resumes after the last chunk `to` recorded. Fails with why, in words for the user:
/// `to` could not be reached, or refused, or rows still lacked after being sent again.
pub async fn upload(
    copy: &Copy,
    settings: &Settings,
    to: &impl Destination,
    report: &(dyn Fn(Status, &[Outcome]) + Sync),
) -> Result<Vec<Outcome>, String> {
    let import = to.start().await.map_err(said)?;
    let mut outcomes: Vec<Outcome> = Vec::new();
    for table in Table::ALL {
        let total = copy.count(table).map_err(read_failed)?;
        let progress = import.tables.iter().find(|progress| progress.name == table);
        let mut after = progress
            .map(|progress| progress.last.clone())
            .unwrap_or_default();
        let mut outcome = Outcome {
            table,
            total,
            sent: progress.map_or(0, |progress| u64::try_from(progress.sent).unwrap_or(0)),
            merged: 0,
            skipped: Vec::new(),
        };
        loop {
            report(
                Status::Sending {
                    table,
                    sent: outcome.sent.min(total),
                    total,
                },
                &with(&outcomes, &outcome),
            );
            let page = copy
                .page(table, &after, chunk_rows(table))
                .map_err(read_failed)?;
            let Some((last, _)) = page.last() else {
                break;
            };
            after = last.clone();
            for chunk in chunks(page) {
                let landing = send(to, &import.id, table, &chunk).await?;
                outcome.sent += chunk.len() as u64;
                outcome.merged += landing.merged as u64;
                outcome.skipped.extend(landing.skipped);
            }
        }
        outcomes.push(outcome);
    }
    to.settings(&import.id, settings).await.map_err(said)?;
    for table in Table::ALL {
        report(Status::Checking { table }, &outcomes);
        verify(copy, to, &import.id, table).await?;
    }
    to.finish(&import.id).await.map_err(said)?;
    report(Status::Done, &outcomes);
    Ok(outcomes)
}

/// Checks every row of `table` against `to`, sends again those it lacks, and checks those again:
/// fails when any still lack.
async fn verify(
    copy: &Copy,
    to: &impl Destination,
    import: &str,
    table: Table,
) -> Result<(), String> {
    let mut after = String::new();
    loop {
        let keys = copy.keys(table, &after, CHECK_IDS).map_err(read_failed)?;
        let Some(last) = keys.last() else {
            return Ok(());
        };
        after = last.clone();
        let missing = to.missing(import, table, &keys).await.map_err(said)?;
        if missing.is_empty() {
            continue;
        }
        let rows = copy.rows(table, &missing).map_err(read_failed)?;
        for chunk in chunks(rows) {
            send(to, import, table, &chunk).await?;
        }
        let still = to.missing(import, table, &missing).await.map_err(said)?;
        if !still.is_empty() {
            return Err(format!(
                "{} rows of {} didn't reach the cloud. Try again.",
                still.len(),
                table.as_str()
            ));
        }
    }
}

/// Sends a chunk of rows, each with its key, after which `table` is up to the last.
async fn send(
    to: &impl Destination,
    import: &str,
    table: Table,
    chunk: &[(String, Value)],
) -> Result<Landing, String> {
    let last = chunk
        .last()
        .map(|(key, _)| key.as_str())
        .unwrap_or_default();
    let rows: Vec<Value> = chunk.iter().map(|(_, row)| row.clone()).collect();
    to.send(import, table, last, &rows).await.map_err(said)
}

/// How many rows a page of `table` holds: the API's most a chunk takes (100 activities,
/// transcripts or images, 500 of most), and only a few saved pages or files, each up to 10 MB,
/// so a page of them is read into memory a few at a time.
fn chunk_rows(table: Table) -> usize {
    match table {
        Table::Links | Table::Files => 5,
        Table::Activities | Table::Transcripts | Table::MessageImages => 100,
        _ => 500,
    }
}

/// `rows` in chunks of at most [`MAX_CHUNK_BYTES`] of JSON each, in order; a row bigger than
/// that alone in its chunk.
fn chunks(rows: Vec<(String, Value)>) -> Vec<Vec<(String, Value)>> {
    let mut chunks = Vec::new();
    let mut chunk = Vec::new();
    let mut size = 0;
    for (key, row) in rows {
        let length = row.to_string().len();
        if !chunk.is_empty() && size + length > MAX_CHUNK_BYTES {
            chunks.push(std::mem::take(&mut chunk));
            size = 0;
        }
        size += length;
        chunk.push((key, row));
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    chunks
}

/// `done` with `current` after it: every table so far, for the report.
fn with(done: &[Outcome], current: &Outcome) -> Vec<Outcome> {
    let mut all = done.to_vec();
    all.push(current.clone());
    all
}

/// The local settings, as the import sends them.
pub fn local_settings(db: &Database) -> rusqlite::Result<Settings> {
    let settings = db.settings();
    let engine = settings.engine()?;
    Ok(Settings {
        run_budget_cents: settings.run_budget_cents()?,
        collect_comments: settings.collect_comments()?,
        auto_run_since: settings.auto_run()?,
        importance: settings.importance_levels()?,
        instructions: settings.instructions()?,
        model: engine.model,
        effort: engine.effort,
        daily_limit: settings.daily_limit()?,
        auto_react: settings.auto_react()?,
        auto_repost: settings.auto_repost()?,
        scheduling: settings.scheduling()?,
        advanced: settings.advanced()?,
        publora_platform: settings.publora_platform()?,
        apify_token: settings.apify_token()?,
        publora_key: settings.publora_key()?,
    })
}

fn write_marker(path: &Path, marker: &Marker) -> Result<(), String> {
    let text = serde_json::to_string(marker).map_err(|error| error.to_string())?;
    std::fs::write(path, text)
        .map_err(|error| format!("{} can't be written: {error}", path.display()))
}

fn said(refused: Refused) -> String {
    refused.message().to_string()
}

fn read_failed(error: rusqlite::Error) -> String {
    format!("the backup copy can't be read: {error}")
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A poisoned lock (a panic while holding it) still holds a whole value: each is only ever
    // replaced whole.
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::cloud::Progress;

    /// The API, as a test keeps it: every row it was sent, by table and key; what it was told to
    /// drop (taken, but not kept, as a request lost on its way); and whether it can be reached.
    #[derive(Default)]
    struct Api {
        kept: Mutex<BTreeMap<Table, BTreeMap<String, Value>>>,
        /// The progress it starts with, as an import begun before.
        progress: Vec<Progress>,
        /// How many chunks of this table it drops before it keeps them.
        drop: Mutex<Option<(Table, usize)>>,
        unreachable: bool,
        sends: AtomicUsize,
        settings: Mutex<Option<Settings>>,
        finished: AtomicBool,
    }

    impl Destination for Api {
        async fn start(&self) -> Result<Import, Refused> {
            if self.unreachable {
                return Err(Refused::Unavailable(
                    "Xsocial couldn't reach its server.".to_string(),
                ));
            }
            Ok(Import {
                id: "import".to_string(),
                tables: self.progress.clone(),
            })
        }

        async fn send(
            &self,
            _import: &str,
            table: Table,
            _last: &str,
            rows: &[Value],
        ) -> Result<Landing, Refused> {
            self.sends.fetch_add(1, Ordering::SeqCst);
            let mut drop = lock(&self.drop);
            if let Some((dropped, left)) = drop.as_mut()
                && *dropped == table
                && *left > 0
            {
                *left -= 1;
                return Ok(Landing {
                    merged: 0,
                    skipped: Vec::new(),
                });
            }
            let mut kept = lock(&self.kept);
            for row in rows {
                kept.entry(table)
                    .or_default()
                    .insert(key(table, row), row.clone());
            }
            Ok(Landing {
                merged: 0,
                skipped: Vec::new(),
            })
        }

        async fn missing(
            &self,
            _import: &str,
            table: Table,
            ids: &[String],
        ) -> Result<Vec<String>, Refused> {
            let kept = lock(&self.kept);
            let held = kept.get(&table);
            Ok(ids
                .iter()
                .filter(|id| held.is_none_or(|held| !held.contains_key(*id)))
                .cloned()
                .collect())
        }

        async fn settings(&self, _import: &str, settings: &Settings) -> Result<(), Refused> {
            *lock(&self.settings) = Some(settings.clone());
            Ok(())
        }

        async fn finish(&self, _import: &str) -> Result<(), Refused> {
            self.finished.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    /// A row's key, as the copy tells it: its id, an activity tag's two, a transcript's proposal.
    fn key(table: Table, row: &Value) -> String {
        match table {
            Table::ActivityTags => {
                format!("{}:{}", row["activityId"], row["tagId"]).replace('"', "")
            }
            Table::Transcripts => row["proposalId"].as_str().unwrap().to_string(),
            Table::Files => row["name"].as_str().unwrap().to_string(),
            _ => row["id"].as_str().unwrap().to_string(),
        }
    }

    /// A data folder of a test's own, removed with everything in it when the test ends.
    struct Folder(PathBuf);

    impl std::ops::Deref for Folder {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A data folder of its own, with a database holding two written posts of two leads (Claude
    /// suggests commenting on Jane's, with one choice, and only celebrating Omar's), a blocked
    /// profile and a tag, written as the app before the cloud wrote them.
    fn folder() -> (Folder, Arc<Database>) {
        let dir = std::env::temp_dir().join(format!("xsocial-backup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(Database::open(dir.join("xsocial.db")).unwrap());
        db.connection()
            .execute_batch(
                "INSERT INTO runs (id, trigger, status, started_at, finished_at)
                     VALUES ('run', 'manual', 'succeeded', 1, 2);
                 INSERT INTO leads (id, linkedin_url, created_at) VALUES
                     ('jane', 'https://www.linkedin.com/in/jane-doe', 1),
                     ('omar', 'https://www.linkedin.com/in/omar-k', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, status, found, added,
                                      started_at, finished_at) VALUES
                     ('s-jane', 'run', 'jane', 'posts', 'succeeded', 1, 1, 1, 2),
                     ('s-omar', 'run', 'omar', 'posts', 'succeeded', 1, 1, 1, 2);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, text,
                                         occurred_at, raw, created_at) VALUES
                     ('a-jane', 'jane', 's-jane', 'post', '7001',
                      'https://www.linkedin.com/posts/1', 'We''re hiring!', 1, '{}', 1),
                     ('a-omar', 'omar', 's-omar', 'post', '7002',
                      'https://www.linkedin.com/posts/2', 'We raised!', 1, '{}', 1);
                 INSERT INTO proposals (id, activity_id, kind, status, suggested_reaction,
                                        suggested_action, suggestion_reason, created_at,
                                        updated_at) VALUES
                     ('p-jane', 'a-jane', 'comment', 'written', 'like', 'comment', 'Because.',
                      1, 2),
                     ('p-omar', 'a-omar', 'comment', 'written', 'celebrate', 'none',
                      'Because.', 1, 2);
                 INSERT INTO choices (id, proposal_id, position, text, reason, pick)
                     VALUES ('c', 'p-jane', 1, 'Congrats!', 'Because.', 1);
                 INSERT INTO blocklist (id, linkedin_url, created_at)
                     VALUES ('b', 'https://www.linkedin.com/in/spam-bot', 1);
                 INSERT INTO tags (id, name, description, created_at, updated_at)
                     VALUES ('t', 'Hiring', 'A job post.', 1, 1);",
            )
            .unwrap();
        (Folder(dir), db)
    }

    /// The copy of `db` in `dir`, as the backup makes it, with the knowledge folder beside it.
    fn copy_of(dir: &Path, db: &Database) -> Copy {
        let path = dir.join("copy.db");
        db.connection()
            .execute("VACUUM INTO ?1", [path.to_string_lossy().to_string()])
            .unwrap();
        Copy::open(&path, &dir.join(crate::knowledge::FOLDER)).unwrap()
    }

    fn quiet(_: Status, _: &[Outcome]) {}

    #[tokio::test]
    async fn sends_every_table_then_the_settings_and_finishes() {
        let (dir, db) = folder();
        let copy = copy_of(&dir, &db);
        let api = Api::default();
        let settings = local_settings(&db).unwrap();

        let outcomes = upload(&copy, &settings, &api, &quiet).await.unwrap();

        let kept = lock(&api.kept);
        assert_eq!(kept[&Table::Leads].len(), 2);
        assert_eq!(kept[&Table::Activities].len(), 2);
        assert_eq!(kept[&Table::Proposals].len(), 2);
        assert_eq!(kept[&Table::Choices].len(), 1);
        assert_eq!(kept[&Table::Blocklist].len(), 1);
        assert_eq!(kept[&Table::Tags].len(), 1);
        let lead = kept[&Table::Leads].values().next().unwrap();
        assert!(
            lead["linkedinUrl"]
                .as_str()
                .unwrap()
                .starts_with("https://www.linkedin.com/in/")
        );
        assert_eq!(
            outcomes
                .iter()
                .map(|outcome| outcome.table)
                .collect::<Vec<_>>(),
            Table::ALL
        );
        assert!(lock(&api.settings).is_some());
        assert!(api.finished.load(Ordering::SeqCst));
    }

    // The chats go with their messages and images; the links with their saved pages, and the
    // uploads, read from the knowledge folder, but nothing hidden in it.
    #[tokio::test]
    async fn sends_the_chats_and_what_the_agent_knows_from_the_knowledge_folder() {
        let (dir, db) = folder();
        db.connection()
            .execute_batch(
                "INSERT INTO chats (id, title, session_id, created_at, updated_at)
                     VALUES ('c', 'Hi', 's', 1, 2);
                 INSERT INTO messages (id, chat_id, role, text, created_at)
                     VALUES ('m', 'c', 'user', 'Hi', 1);
                 INSERT INTO messages (id, chat_id, role, text, tool_input, tool_status,
                                       created_at)
                     VALUES ('t', 'c', 'tool', 'list_leads', '{\"search\":\"jane\"}', 'done', 2);
                 INSERT INTO message_images (id, message_id, position, media_type, data)
                     VALUES ('i', 'm', 0, 'image/png', x'89504e47');
                 INSERT INTO links (id, url, title, file, fetched_at, created_at)
                     VALUES ('l', 'https://janedoe.com/about', 'About', 'l.md', 1, 1);
                 INSERT INTO links (id, url, title, file, fetched_at, created_at)
                     VALUES ('k', 'https://janedoe.com/cv', NULL, 'k.pdf', 1, 1);",
            )
            .unwrap();
        let knowledge = dir.join(crate::knowledge::FOLDER);
        for (path, bytes) in [
            ("links/l.md", "# About"),
            ("files/cv.md", "# CV"),
            ("files/.DS_Store", "x"),
        ] {
            let path = knowledge.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let copy = copy_of(&dir, &db);
        let api = Api::default();

        upload(&copy, &local_settings(&db).unwrap(), &api, &quiet)
            .await
            .unwrap();

        let kept = lock(&api.kept);
        assert_eq!(kept[&Table::Chats]["c"]["sessionId"], "s");
        assert_eq!(
            kept[&Table::Messages]["t"]["toolInput"],
            serde_json::json!({ "search": "jane" })
        );
        assert_eq!(kept[&Table::MessageImages]["i"]["data"], "iVBORw==");
        assert_eq!(kept[&Table::Links]["l"]["data"], "IyBBYm91dA==");
        assert_eq!(
            kept[&Table::Links]["k"]["data"],
            Value::Null,
            "its saved page is gone: the API says so"
        );
        let files: Vec<&String> = kept[&Table::Files].keys().collect();
        assert_eq!(files, ["cv.md"]);
        assert_eq!(kept[&Table::Files]["cv.md"]["data"], "IyBDVg==");
    }

    #[tokio::test]
    async fn resumes_after_the_last_chunk_the_api_recorded() {
        let (dir, db) = folder();
        let copy = copy_of(&dir, &db);
        let leads = copy.keys(Table::Leads, "", 10).unwrap();
        let api = Api {
            progress: vec![Progress {
                name: Table::Leads,
                last: leads[0].clone(),
                sent: 1,
            }],
            ..Api::default()
        };

        let outcomes = upload(&copy, &local_settings(&db).unwrap(), &api, &quiet)
            .await
            .unwrap();

        // Only the second lead was sent with the leads; the check found the first missing, and
        // sent it again.
        assert_eq!(outcomes[0].sent, 2, "one sent before, one now");
        assert_eq!(lock(&api.kept)[&Table::Leads].len(), 2);
    }

    #[tokio::test]
    async fn sends_again_what_did_not_land_and_fails_when_it_still_does_not() {
        let (dir, db) = folder();
        let copy = copy_of(&dir, &db);
        let lost_once = Api {
            drop: Mutex::new(Some((Table::Activities, 1))),
            ..Api::default()
        };

        upload(&copy, &local_settings(&db).unwrap(), &lost_once, &quiet)
            .await
            .unwrap();
        assert_eq!(lock(&lost_once.kept)[&Table::Activities].len(), 2);

        let always_lost = Api {
            drop: Mutex::new(Some((Table::Tags, 10))),
            ..Api::default()
        };
        let failed = upload(&copy, &local_settings(&db).unwrap(), &always_lost, &quiet).await;
        assert_eq!(
            failed.unwrap_err(),
            "1 rows of tags didn't reach the cloud. Try again."
        );
        assert!(!always_lost.finished.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn says_why_when_the_cloud_cannot_be_reached() {
        let (dir, db) = folder();
        let copy = copy_of(&dir, &db);
        let api = Api {
            unreachable: true,
            ..Api::default()
        };

        let failed = upload(&copy, &local_settings(&db).unwrap(), &api, &quiet).await;

        assert_eq!(failed.unwrap_err(), "Xsocial couldn't reach its server.");
    }

    // The first start after the update: needed, held, and the session to forget; once done, let
    // go, and the next start goes on as before.
    #[tokio::test]
    async fn holds_the_device_until_its_data_is_in_the_cloud() {
        let (dir, db) = folder();
        let presence = Presence::default();
        let (backup, first) = Backup::open(&dir, db.clone(), presence.clone(), || {}).unwrap();
        assert!(first && backup.needed() && presence.held());
        let (_, again) = Backup::open(&dir, db.clone(), presence.clone(), || {}).unwrap();
        assert!(!again, "the session is forgotten once");

        // A run under way first: the backup waits for it.
        let looked = AtomicUsize::new(0);
        let busy = || match looked.fetch_add(1, Ordering::SeqCst) {
            0 => vec![Busy::Run],
            _ => Vec::new(),
        };
        let api = Api::default();
        backup.run(busy, &api).await;

        assert_eq!(backup.report().status, Status::Done);
        assert!(!backup.needed() && !presence.held());
        assert!(looked.load(Ordering::SeqCst) >= 2, "it waited for the run");
        assert!(api.finished.load(Ordering::SeqCst));
        let marker = backup.marker();
        assert_eq!(marker.stage, Stage::Moved);
        assert!(
            marker.copy.unwrap().exists(),
            "the copy stays beside the database"
        );

        let (reopened, first) = Backup::open(&dir, db, presence.clone(), || {}).unwrap();
        assert!(!first && !reopened.needed() && !presence.held());
    }

    // Cut short, it resumes from the same copy, and says why it stopped.
    #[tokio::test]
    async fn resumes_from_the_same_copy_after_a_failure() {
        let (dir, db) = folder();
        let presence = Presence::default();
        let (backup, _) = Backup::open(&dir, db.clone(), presence.clone(), || {}).unwrap();
        let unreachable = Api {
            unreachable: true,
            ..Api::default()
        };

        backup.run(Vec::new, &unreachable).await;

        assert_eq!(
            backup.report().status,
            Status::Failed {
                reason: "Xsocial couldn't reach its server.".to_string()
            }
        );
        assert!(presence.held(), "still held");
        let copy = backup.marker().copy.unwrap();
        // Changed after the copy: not sent, as the copy is what moves.
        db.connection()
            .execute(
                "INSERT INTO tags (id, name, description, created_at, updated_at)
                 VALUES ('later', 'Later', 'Made after the copy.', 3, 3)",
                [],
            )
            .unwrap();
        let api = Api::default();
        backup.run(Vec::new, &api).await;
        assert_eq!(backup.marker().copy.unwrap(), copy);
        assert_eq!(lock(&api.kept)[&Table::Tags].len(), 1);
        assert!(!presence.held());
    }
}
