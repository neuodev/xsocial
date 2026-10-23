//! The app's SQLite database. The schema lives in `migrations/`, its only source; the queries
//! live in `models/`, one module per table; the rest of the app goes through the models:
//!
//! ```ignore
//! let at_login = db.settings().launch_at_login()?;
//! ```
//!
//! The org's data lives on the API now (docs/cloud.md); this database keeps what the device
//! keeps for itself (its settings, the user's folders), and what it held before, which the move
//! to the cloud (backup.rs) reads from a copy of it.
//!
//! Conventions, as in xhire:
//! - **STRICT tables.** SQLite rejects a value of the wrong type instead of storing it.
//! - **Timestamps** are `INTEGER` milliseconds since the epoch ([`now`]).
//! - **Enums** are kebab-case `TEXT` with a `CHECK`, mirrored by a Rust enum per column.
//! - **Our own IDs** are random UUIDs.
//! - **Columns** are snake_case in SQL and in Rust; rows reach the window as camelCase JSON.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

// The schema, oldest first. Each runs once, in order; SQLite's `user_version` remembers how
// many have run. Never edit one that has shipped: add the next file instead.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_mcp.sql"),
    include_str!("../migrations/0003_no_mcp_token.sql"),
    include_str!("../migrations/0004_lead_picture.sql"),
    include_str!("../migrations/0005_target_picture.sql"),
    include_str!("../migrations/0006_proposals.sql"),
    include_str!("../migrations/0007_target_author_url.sql"),
    include_str!("../migrations/0008_seen.sql"),
    include_str!("../migrations/0009_no_reactions.sql"),
    include_str!("../migrations/0010_lead_notes.sql"),
    include_str!("../migrations/0011_chats.sql"),
    include_str!("../migrations/0012_tool_steps.sql"),
    include_str!("../migrations/0013_message_proposals.sql"),
    include_str!("../migrations/0014_publora.sql"),
    include_str!("../migrations/0015_publishing.sql"),
    include_str!("../migrations/0016_reposts.sql"),
    include_str!("../migrations/0017_knowledge.sql"),
    include_str!("../migrations/0018_folders.sql"),
    include_str!("../migrations/0019_summaries.sql"),
    include_str!("../migrations/0020_budgets.sql"),
    include_str!("../migrations/0021_post_actions.sql"),
    include_str!("../migrations/0022_lead_details.sql"),
    include_str!("../migrations/0023_seen_by_acting.sql"),
    include_str!("../migrations/0024_tool_output.sql"),
    include_str!("../migrations/0025_engagement.sql"),
    include_str!("../migrations/0026_plans.sql"),
    include_str!("../migrations/0027_notes.sql"),
    include_str!("../migrations/0028_transcripts.sql"),
    include_str!("../migrations/0029_auto_run.sql"),
    include_str!("../migrations/0030_lead_headlines.sql"),
    include_str!("../migrations/0031_engagement.sql"),
    include_str!("../migrations/0032_daily_limit.sql"),
    include_str!("../migrations/0033_blocklist.sql"),
    include_str!("../migrations/0034_scheduling.sql"),
    include_str!("../migrations/0035_by_hand.sql"),
    include_str!("../migrations/0036_schedules.sql"),
    include_str!("../migrations/0037_engagements.sql"),
    include_str!("../migrations/0038_scheduled.sql"),
    include_str!("../migrations/0039_done.sql"),
    include_str!("../migrations/0040_proposals.sql"),
    include_str!("../migrations/0041_settled.sql"),
    include_str!("../migrations/0042_engine.sql"),
    include_str!("../migrations/0043_share.sql"),
    include_str!("../migrations/0044_thread.sql"),
    include_str!("../migrations/0045_tags.sql"),
    include_str!("../migrations/0046_responses.sql"),
    include_str!("../migrations/0047_profile_views.sql"),
    include_str!("../migrations/0048_images.sql"),
    include_str!("../migrations/0049_page.sql"),
    include_str!("../migrations/0050_research.sql"),
    include_str!("../migrations/0051_refs.sql"),
    include_str!("../migrations/0052_ref_notes.sql"),
    include_str!("../migrations/0053_checks.sql"),
    include_str!("../migrations/0054_repair.sql"),
    include_str!("../migrations/0055_budgets.sql"),
    include_str!("../migrations/0056_tiers.sql"),
    include_str!("../migrations/0057_run_budget.sql"),
    include_str!("../migrations/0058_snooze.sql"),
];

/// The open database, shared by the commands the window calls and the background monitor.
/// A SQLite connection cannot be used from two threads at once, so the one connection sits
/// behind a lock, held for the length of one model call.
pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    /// Opens the database file, creating it if it does not exist, and brings its schema up to
    /// date.
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::setup(Connection::open(path)?)
    }

    /// A fresh database in memory that vanishes when dropped: one per test.
    #[cfg(test)]
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(mut connection: Connection) -> rusqlite::Result<Self> {
        // SQLite leaves foreign keys unenforced unless asked, per connection. WAL lets reads
        // carry on while a write is in progress, and the busy timeout makes a query wait for a
        // lock rather than fail at once.
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "journal_mode", "wal")?;
        connection.busy_timeout(Duration::from_secs(5))?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// The connection, for the length of one model call. A thread that panicked while holding
    /// the lock "poisons" it; SQLite rolls back whatever that thread left unfinished, so the
    /// connection is still sound and is used anyway.
    pub(crate) fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

// Runs the migrations this database has not run yet, each in one transaction with the bump of
// `user_version`, so a failed migration leaves the schema as it was. A database at version 1
// skips 0001 and runs 0002 onwards.
//
// Foreign keys are off while they run, as SQLite's own procedure for changing a table asks
// (https://sqlite.org/lang_altertable.html#otheralter): rebuilding a table means dropping the
// old one, which with them on would delete, or refuse to delete, the rows that point at it.
// Before each migration commits, `foreign_key_check` makes sure every reference still holds,
// so turning them off cannot leave a broken one behind.
fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    let applied: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    connection.pragma_update(None, "foreign_keys", false)?;
    let migrated = run_migrations(connection, applied);
    connection.pragma_update(None, "foreign_keys", true)?;
    migrated
}

fn run_migrations(connection: &mut Connection, applied: i64) -> rusqlite::Result<()> {
    for (version, sql) in (1_i64..).zip(MIGRATIONS) {
        if version <= applied {
            continue;
        }
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        let broken: i64 =
            transaction.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })?;
        if broken > 0 {
            // Dropping the transaction rolls the migration back.
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
                Some(format!(
                    "migration {version} left {broken} broken foreign keys"
                )),
            ));
        }
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
    }
    Ok(())
}

/// A new row's id: a random UUID, e.g. "3b241101-e2bb-4255-8caf-4136c566a962".
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Milliseconds since the Unix epoch, how every timestamp is stored. A clock set before 1970
/// reads as 0.
pub fn now() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pragma(db: &Database, name: &str) -> i64 {
        db.connection()
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
    }

    fn latest() -> i64 {
        i64::try_from(MIGRATIONS.len()).unwrap()
    }

    // Runs the migrations after the database's version through `last` and no further, with
    // foreign keys off as `migrate` does, so a test checks one migration before later ones change
    // the schema again: at version 36, `migrate_through(connection, 37)` runs 0037 alone.
    fn migrate_through(connection: &mut Connection, last: usize) {
        let applied: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let applied = usize::try_from(applied).unwrap();
        connection
            .pragma_update(None, "foreign_keys", false)
            .unwrap();
        for sql in MIGRATIONS.iter().take(last).skip(applied) {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(last).unwrap())
            .unwrap();
        connection
            .pragma_update(None, "foreign_keys", true)
            .unwrap();
    }

    #[test]
    fn migrates_a_new_database_to_the_latest_version() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(pragma(&db, "user_version"), latest());
    }

    #[test]
    fn running_the_migrations_again_changes_nothing() {
        let db = Database::open_in_memory().unwrap();

        migrate(&mut db.connection()).unwrap();

        assert_eq!(pragma(&db, "user_version"), latest());
    }

    // A database at 0002, with the MCP token it allowed saved, keeps its Apify token through the
    // settings table's rebuild in 0003 and loses the MCP token, whose key is no longer allowed.
    #[test]
    fn upgrades_an_existing_database_keeping_its_settings() {
        let mut connection = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(2) {
            connection.execute_batch(sql).unwrap();
        }
        connection.pragma_update(None, "user_version", 2).unwrap();
        connection
            .execute_batch(
                "INSERT INTO settings (key, value) VALUES ('apify-token', 'apify_api_1');
                 INSERT INTO settings (key, value) VALUES ('mcp-token', 'xsocial_1');",
            )
            .unwrap();

        migrate(&mut connection).unwrap();

        let keys: Vec<String> = connection
            .prepare("SELECT key || '=' || value FROM settings ORDER BY key")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(keys, ["apify-token=apify_api_1"]);
        let refused = connection.execute(
            "INSERT INTO settings (key, value) VALUES ('mcp-token', 'x')",
            [],
        );
        assert!(refused.is_err());
    }

    // A database at 0036 with three of a lead's posts: one liked through Publora, one reposted and
    // commented on by hand, one in review with nothing made. 0037 moves what was made to the
    // engagements, and a proposal still reads it as before, through `proposals_engaged_view`.
    #[test]
    fn moves_what_proposals_made_to_the_engagements() {
        let mut connection = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(36) {
            connection.execute_batch(sql).unwrap();
        }
        connection.pragma_update(None, "user_version", 36).unwrap();
        connection
            .execute_batch(
                "INSERT INTO leads (id, linkedin_url, created_at)
                     VALUES ('jane', 'https://www.linkedin.com/in/jane', 1);
                 INSERT INTO runs (id, trigger, started_at) VALUES ('run', 'manual', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
                     VALUES ('scrape', 'run', 'jane', 'posts', 1);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, raw,
                     created_at)
                 VALUES ('a1', 'jane', 'scrape', 'post', '1', 'u', '{}', 1),
                     ('a2', 'jane', 'scrape', 'post', '2', 'u', '{}', 1),
                     ('a3', 'jane', 'scrape', 'post', '3', 'u', '{}', 1);
                 INSERT INTO proposals (id, activity_id, kind, status, planned_reaction, reaction,
                     reacted_at, reacted_by, created_at, updated_at)
                 VALUES ('p1', 'a1', 'comment', 'published', 'like', 'like', 10, 'publora', 1, 10);
                 INSERT INTO proposals (id, activity_id, kind, status, planned_repost,
                     reposted_at, reposted_by, text, published_at, commented_by, created_at,
                     updated_at)
                 VALUES ('p2', 'a2', 'comment', 'published', 1, 20, 'user', 'Well said', 21,
                     'user', 1, 21);
                 INSERT INTO proposals (id, activity_id, kind, status, planned_reaction,
                     created_at, updated_at)
                 VALUES ('p3', 'a3', 'comment', 'proposed', 'like', 1, 1);",
            )
            .unwrap();

        migrate_through(&mut connection, 37);

        let engagements: Vec<String> = connection
            .prepare(
                "SELECT activity_id || ' ' || part || ' ' || source || ' ' || made_at
                 FROM engagements ORDER BY activity_id, made_at",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            engagements,
            [
                "a1 reaction schedule 10",
                "a2 repost extension 20",
                "a2 comment extension 21",
            ]
        );
        let read = |id: &str| {
            connection
                .query_row(
                    "SELECT coalesce(reacted_by, '-') || ' ' || coalesce(reposted_by, '-') || ' '
                         || coalesce(text, '-') || ' ' || coalesce(commented_by, '-')
                     FROM proposals_engaged_view WHERE id = ?1",
                    [id],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        assert_eq!(read("p1"), "publora - - -");
        // A comment made by hand keeps its text on its engagement, no longer on the proposal.
        assert_eq!(read("p2"), "- user Well said user");
        assert_eq!(read("p3"), "- - - -");
        // 0037 moves what was made, not what was due: nothing is scheduled.
        let scheduled: i64 = connection
            .query_row("SELECT count(*) FROM schedules", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheduled, 0);
    }

    // A database at 0037 with three proposals: one with a like planned on its own at 50, one
    // approved with its comment due at 60, and one whose approved comment Publora published.
    // 0038 moves what each had due to the schedules, and a proposal still reads it as before.
    #[test]
    fn moves_what_proposals_had_due_to_the_schedules() {
        let mut connection = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(37) {
            connection.execute_batch(sql).unwrap();
        }
        connection.pragma_update(None, "user_version", 37).unwrap();
        connection
            .execute_batch(
                "INSERT INTO leads (id, linkedin_url, created_at)
                     VALUES ('jane', 'https://www.linkedin.com/in/jane', 1);
                 INSERT INTO runs (id, trigger, started_at) VALUES ('run', 'manual', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
                     VALUES ('scrape', 'run', 'jane', 'posts', 1);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, raw,
                     created_at)
                 VALUES ('a1', 'jane', 'scrape', 'post', '1', 'u', '{}', 1),
                     ('a2', 'jane', 'scrape', 'post', '2', 'u', '{}', 1),
                     ('a3', 'jane', 'scrape', 'post', '3', 'u', '{}', 1);
                 INSERT INTO proposals (id, activity_id, kind, status, planned_reaction,
                     reaction_due_at, created_at, updated_at)
                 VALUES ('p1', 'a1', 'comment', 'proposed', 'like', 50, 1, 1);
                 INSERT INTO proposals (id, activity_id, kind, status, text, scheduled_at,
                     created_at, updated_at)
                 VALUES ('p2', 'a2', 'reply', 'queued', 'Thanks!', 60, 1, 1),
                     ('p3', 'a3', 'reply', 'published', 'Well said', 70, 1, 71);
                 INSERT INTO engagements (id, activity_id, part, text, linkedin_urn, source,
                     made_at, created_at)
                 VALUES ('e3', 'a3', 'comment', 'Well said', 'urn:li:comment:3', 'schedule', 71,
                     71);",
            )
            .unwrap();

        migrate_through(&mut connection, 38);

        let schedules: Vec<String> = connection
            .prepare(
                "SELECT proposal_id || ' ' || part || ' ' || coalesce(reaction, text) || ' '
                     || due_at || ' ' || status || ' ' || coalesce(engagement_id, '-')
                 FROM schedules ORDER BY proposal_id",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            schedules,
            [
                "p1 reaction like 50 scheduled -",
                "p2 comment Thanks! 60 scheduled -",
                "p3 comment Well said 70 done e3",
            ]
        );
        let read = |id: &str| {
            connection
                .query_row(
                    "SELECT coalesce(reaction_due_at, '-') || ' ' || coalesce(text, '-') || ' '
                         || coalesce(scheduled_at, '-')
                     FROM proposals_engaged_view WHERE id = ?1",
                    [id],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        assert_eq!(read("p1"), "50 - -");
        assert_eq!(read("p2"), "- Thanks! 60");
        assert_eq!(read("p3"), "- Well said 70");
    }

    // A database at 0038 with three activities: one whose proposal was declined, one whose
    // proposal is still queued, and one in review. 0039 marks only the declined one done, at the
    // time its proposal last changed.
    #[test]
    fn marks_done_what_the_user_finished_with() {
        let mut connection = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(38) {
            connection.execute_batch(sql).unwrap();
        }
        connection.pragma_update(None, "user_version", 38).unwrap();
        connection
            .execute_batch(
                "INSERT INTO leads (id, linkedin_url, created_at)
                     VALUES ('jane', 'https://www.linkedin.com/in/jane', 1);
                 INSERT INTO runs (id, trigger, started_at) VALUES ('run', 'manual', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
                     VALUES ('scrape', 'run', 'jane', 'posts', 1);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, raw,
                     created_at)
                 VALUES ('a1', 'jane', 'scrape', 'post', '1', 'u', '{}', 1),
                     ('a2', 'jane', 'scrape', 'post', '2', 'u', '{}', 1),
                     ('a3', 'jane', 'scrape', 'post', '3', 'u', '{}', 1);
                 INSERT INTO proposals (id, activity_id, kind, status, created_at, updated_at)
                 VALUES ('p1', 'a1', 'reply', 'declined', 1, 40),
                     ('p2', 'a2', 'reply', 'queued', 1, 50),
                     ('p3', 'a3', 'reply', 'proposed', 1, 60);",
            )
            .unwrap();

        migrate(&mut connection).unwrap();

        // 0041 renamed `done_at` to `settled_at`, its values kept.
        let done: Vec<String> = connection
            .prepare("SELECT id || ' ' || coalesce(settled_at, '-') FROM activities ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(done, ["a1 40", "a2 -", "a3 -"]);
    }

    // A database at 0039 with five proposals, one of each old status, and one that failed to
    // send with a schedule of its own. 0040 keeps only where writing stands: written, but for one
    // still being written and one whose writing failed.
    #[test]
    fn keeps_only_where_writing_a_proposal_stands() {
        let mut connection = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(39) {
            connection.execute_batch(sql).unwrap();
        }
        connection.pragma_update(None, "user_version", 39).unwrap();
        connection
            .execute_batch(
                "INSERT INTO leads (id, linkedin_url, created_at)
                     VALUES ('jane', 'https://www.linkedin.com/in/jane', 1);
                 INSERT INTO runs (id, trigger, started_at) VALUES ('run', 'manual', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
                     VALUES ('scrape', 'run', 'jane', 'posts', 1);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, raw,
                     created_at)
                 VALUES ('a1', 'jane', 'scrape', 'post', '1', 'u', '{}', 1),
                     ('a2', 'jane', 'scrape', 'post', '2', 'u', '{}', 1),
                     ('a3', 'jane', 'scrape', 'post', '3', 'u', '{}', 1),
                     ('a4', 'jane', 'scrape', 'post', '4', 'u', '{}', 1),
                     ('a5', 'jane', 'scrape', 'post', '5', 'u', '{}', 1);
                 INSERT INTO proposals (id, activity_id, kind, status, error, created_at,
                     updated_at)
                 VALUES ('p1', 'a1', 'reply', 'writing', NULL, 1, 1),
                     ('p2', 'a2', 'reply', 'failed', 'Claude is down', 1, 1),
                     ('p3', 'a3', 'reply', 'failed', 'Publora is down', 1, 1),
                     ('p4', 'a4', 'reply', 'queued', NULL, 1, 1),
                     ('p5', 'a5', 'reply', 'declined', NULL, 1, 1);
                 INSERT INTO schedules (id, proposal_id, part, text, due_at, status, error,
                     created_at, updated_at)
                 VALUES ('s3', 'p3', 'comment', 'Hi', 5, 'failed', 'Publora is down', 1, 1);",
            )
            .unwrap();

        migrate(&mut connection).unwrap();

        let proposals: Vec<String> = connection
            .prepare("SELECT id || ' ' || status || ' ' || coalesce(error, '-') FROM proposals ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            proposals,
            [
                "p1 writing -",
                "p2 failed Claude is down",
                "p3 written -",
                "p4 written -",
                "p5 written -",
            ]
        );
    }

    // A database at 0042 with a post shared as a ugcPost, a repost shared as a share, one whose
    // item has neither, and a comment. 0043 keeps the two shares' ids, 0044 the posts their
    // reactions go to (the repost's original), given as a string or a number; none for the
    // others.
    #[test]
    fn keeps_each_posts_share_and_thread_ids() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate_through(&mut connection, 42);
        connection
            .execute_batch(
                r#"INSERT INTO leads (id, linkedin_url, created_at)
                     VALUES ('ammar', 'https://www.linkedin.com/in/ammar', 1);
                 INSERT INTO runs (id, trigger, started_at) VALUES ('run', 'manual', 1);
                 INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
                     VALUES ('scrape', 'run', 'ammar', 'posts', 1);
                 INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, raw,
                     created_at, target_url)
                 VALUES
                     ('ugc', 'ammar', 'scrape', 'post', '1', 'u',
                      '{"shareUrn":"urn:li:ugcPost:7514314028903628801",
                        "engagement":{"id":"1"}}', 1, NULL),
                     ('share', 'ammar', 'scrape', 'post', '2', 'u',
                      '{"shareUrn":"urn:li:share:7510397338985578496",
                        "engagement":{"id":7511362482314268672}}', 1,
                      'https://www.linkedin.com/posts/ammar'),
                     ('none', 'ammar', 'scrape', 'post', '3', 'u', '{}', 1, NULL),
                     ('comment', 'ammar', 'scrape', 'comment', '4', 'u',
                      '{"shareUrn":"urn:li:share:9","engagement":{"id":"9"}}', 1,
                      'https://www.linkedin.com/posts/x');"#,
            )
            .unwrap();

        migrate(&mut connection).unwrap();

        let ids: Vec<String> = connection
            .prepare(
                "SELECT id || ' ' || coalesce(share_id, '-') || ' ' || coalesce(thread_id, '-')
                 FROM activities ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            ids,
            [
                "comment - -",
                "none - -",
                "share 7510397338985578496 7511362482314268672",
                "ugc 7514314028903628801 1",
            ]
        );
    }

    #[test]
    fn enforces_foreign_keys() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(pragma(&db, "foreign_keys"), 1);
    }
}
