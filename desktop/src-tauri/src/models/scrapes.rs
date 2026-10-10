//! Scrapes: one Apify actor run within a monitor run, for one lead and one source of activity.
//! A run over three leads has six (posts and comments for each).

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::text_enum;

/// Which of a lead's activities a scrape collects; each is a different Apify actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// What they published or reposted.
    Posts,
    /// What they commented on others' posts.
    Comments,
    /// The posts they reacted to. No longer collected (it is not in [`Source::ALL`]): kept so the
    /// scrapes of earlier runs still read, and so collecting reactions again is one line.
    Reactions,
}

text_enum!(Source {
    Posts => "posts",
    Comments => "comments",
    Reactions => "reactions",
});

impl Source {
    /// Every source a run scrapes, in order. Reactions are left out: the user does not follow
    /// them, and leaving them out saves a third of each run's Apify cost.
    pub const ALL: [Source; 2] = [Source::Posts, Source::Comments];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Succeeded,
    Failed,
}

text_enum!(Status {
    Running => "running",
    Succeeded => "succeeded",
    Failed => "failed",
});

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scrape {
    pub id: String,
    pub run_id: String,
    pub lead_id: String,
    pub source: Source,
    pub status: Status,
    /// The actor run on Apify, to look it up in the Apify console; `None` until it has started.
    pub apify_run_id: Option<String>,
    /// Items inside the 72-hour window, and how many of those were new; set on success.
    pub found: Option<i64>,
    pub added: Option<i64>,
    /// Why it failed; set on failure.
    pub error: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

impl Scrape {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            run_id: row.get("run_id")?,
            lead_id: row.get("lead_id")?,
            source: row.get("source")?,
            status: row.get("status")?,
            apify_run_id: row.get("apify_run_id")?,
            found: row.get("found")?,
            added: row.get("added")?,
            error: row.get("error")?,
            started_at: row.get("started_at")?,
            finished_at: row.get("finished_at")?,
        })
    }
}

pub struct Scrapes<'a> {
    db: &'a Database,
}

impl<'a> Scrapes<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Starts collecting one source of one lead's activity, within a run.
    pub fn start(&self, run_id: &str, lead_id: &str, source: Source) -> rusqlite::Result<Scrape> {
        self.db.connection().query_row(
            "INSERT INTO scrapes (id, run_id, lead_id, source, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5) RETURNING *",
            params![new_id(), run_id, lead_id, source, now()],
            Scrape::from_row,
        )
    }

    /// Records the Apify actor run doing the scrape, once Apify has accepted it.
    pub fn started_on_apify(&self, id: &str, apify_run_id: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE scrapes SET apify_run_id = ?2 WHERE id = ?1",
            params![id, apify_run_id],
        )?;
        Ok(())
    }

    /// Ends a running scrape that collected `found` activities, `added` of them new.
    pub fn succeed(&self, id: &str, found: i64, added: i64) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE scrapes SET status = 'succeeded', found = ?2, added = ?3, finished_at = ?4
             WHERE id = ?1 AND status = 'running'",
            params![id, found, added, now()],
        )?;
        Ok(())
    }

    /// Ends a running scrape that could not collect anything, and why.
    pub fn fail(&self, id: &str, error: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE scrapes SET status = 'failed', error = ?2, finished_at = ?3
             WHERE id = ?1 AND status = 'running'",
            params![id, error, now()],
        )?;
        Ok(())
    }

    /// Fails every scrape still marked running, as `Runs::fail_interrupted` does for runs, at
    /// launch. Returns how many it failed.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE scrapes SET status = 'failed', error = 'interrupted: the app quit',
             finished_at = ?1 WHERE status = 'running'",
            [now()],
        )
    }

    /// When the latest successful scrape of this source for this lead started, in milliseconds;
    /// `None` if none has succeeded yet (a new lead, or one whose scrapes always failed).
    pub fn last_success(&self, lead_id: &str, source: Source) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            "SELECT max(started_at) FROM scrapes
             WHERE lead_id = ?1 AND source = ?2 AND status = 'succeeded'",
            params![lead_id, source],
            |row| row.get(0),
        )
    }

    /// A run's scrapes, in the order they started.
    pub fn for_run(&self, run_id: &str) -> rusqlite::Result<Vec<Scrape>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM scrapes WHERE run_id = ?1 ORDER BY started_at, rowid")?;
        let rows = statement.query_map([run_id], Scrape::from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    // A run and a lead to scrape in it.
    fn setup(db: &Database) -> (String, String) {
        let run = db.runs().start(None).unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        (run.id, lead.id)
    }

    #[test]
    fn knows_when_a_source_last_succeeded_for_a_lead() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        assert_eq!(
            db.scrapes().last_success(&lead_id, Source::Posts).unwrap(),
            None
        );

        let failed = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Posts)
            .unwrap();
        db.scrapes().fail(&failed.id, "402").unwrap();
        assert_eq!(
            db.scrapes().last_success(&lead_id, Source::Posts).unwrap(),
            None
        );

        let run = db.runs().start(None).unwrap();
        let ok = db
            .scrapes()
            .start(&run.id, &lead_id, Source::Posts)
            .unwrap();
        db.scrapes().succeed(&ok.id, 0, 0).unwrap();
        let last = db.scrapes().last_success(&lead_id, Source::Posts).unwrap();
        assert_eq!(last, Some(ok.started_at));
        assert_eq!(
            db.scrapes()
                .last_success(&lead_id, Source::Comments)
                .unwrap(),
            None
        );
    }

    #[test]
    fn records_a_successful_scrape() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);

        let scrape = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Posts)
            .unwrap();
        db.scrapes()
            .started_on_apify(&scrape.id, "apify-run-1")
            .unwrap();
        db.scrapes().succeed(&scrape.id, 5, 2).unwrap();

        let [done] = db.scrapes().for_run(&run_id).unwrap().try_into().unwrap();
        assert_eq!(done.status, Status::Succeeded);
        assert_eq!(done.apify_run_id.as_deref(), Some("apify-run-1"));
        assert_eq!((done.found, done.added), (Some(5), Some(2)));
        assert_eq!(done.error, None);
        assert!(done.finished_at.is_some());
    }

    #[test]
    fn records_a_failed_scrape_once() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        let scrape = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Comments)
            .unwrap();

        db.scrapes()
            .fail(&scrape.id, "Apify answered 402 Payment Required")
            .unwrap();
        db.scrapes().succeed(&scrape.id, 1, 1).unwrap();

        let [done] = db.scrapes().for_run(&run_id).unwrap().try_into().unwrap();
        assert_eq!(done.status, Status::Failed);
        assert_eq!(
            done.error.as_deref(),
            Some("Apify answered 402 Payment Required")
        );
        assert_eq!(done.found, None);
    }

    #[test]
    fn scrapes_each_source_of_a_lead_once_per_run() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        for source in Source::ALL {
            db.scrapes().start(&run_id, &lead_id, source).unwrap();
        }

        assert!(
            db.scrapes()
                .start(&run_id, &lead_id, Source::Posts)
                .is_err()
        );
        let sources: Vec<Source> = db
            .scrapes()
            .for_run(&run_id)
            .unwrap()
            .into_iter()
            .map(|s| s.source)
            .collect();
        assert_eq!(sources, Source::ALL);
    }

    #[test]
    fn refuses_more_new_activities_than_found() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        let scrape = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Reactions)
            .unwrap();

        assert!(db.scrapes().succeed(&scrape.id, 1, 2).is_err());
    }

    #[test]
    fn fails_scrapes_interrupted_by_a_quit() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        db.scrapes()
            .start(&run_id, &lead_id, Source::Posts)
            .unwrap();

        assert_eq!(db.scrapes().fail_interrupted().unwrap(), 1);

        let [done] = db.scrapes().for_run(&run_id).unwrap().try_into().unwrap();
        assert_eq!(done.status, Status::Failed);
        assert_eq!(done.error.as_deref(), Some("interrupted: the app quit"));
    }
}
