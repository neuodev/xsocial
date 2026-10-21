//! Scrapes: one Apify actor run within a monitor run, for one lead and one source of activity.
//! A run over three leads has six (posts and comments for each).

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::text_enum;
use crate::priority::Tier;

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
    /// Every source a run can scrape, in order. Reactions are left out: the user does not follow
    /// them, and leaving them out saves a third of each run's Apify cost. The monitor picks its
    /// own from the settings; the tests go through every one.
    #[cfg(test)]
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
    /// What Apify charged for it, in US dollars, once it said; `None` for the scrapes of a run
    /// shared by every lead, whose cost is on the run's usage.
    pub cost_usd: Option<f64>,
    /// The tier the lead was in when a run checked it (src/priority.rs); `None` for the scrapes
    /// before runs recorded it.
    pub tier: Option<Tier>,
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
            cost_usd: row.get("cost_usd")?,
            tier: row.get("tier")?,
            started_at: row.get("started_at")?,
            finished_at: row.get("finished_at")?,
        })
    }
}

/// What checking one lead cost on Apify, once: one scrape's charge, for the costs of the leads
/// (src/analytics/costs.rs).
#[derive(Debug, Clone, PartialEq)]
pub struct Charge {
    pub lead_id: String,
    /// When the scrape started, in milliseconds.
    pub at: i64,
    pub usd: f64,
}

pub struct Scrapes<'a> {
    db: &'a Database,
}

impl<'a> Scrapes<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Starts collecting one source of one lead's activity, within a run, its tier not recorded.
    /// Only the tests and their fixtures start one so; a run uses [`Self::start_check`].
    #[cfg(test)]
    pub fn start(&self, run_id: &str, lead_id: &str, source: Source) -> rusqlite::Result<Scrape> {
        self.insert(run_id, lead_id, source, None)
    }

    /// Starts a run's check of one source of a lead, in the tier the lead was in then, for the
    /// run's report to say how much of each tier it reached.
    pub fn start_check(
        &self,
        run_id: &str,
        lead_id: &str,
        source: Source,
        tier: Tier,
    ) -> rusqlite::Result<Scrape> {
        self.insert(run_id, lead_id, source, Some(tier))
    }

    fn insert(
        &self,
        run_id: &str,
        lead_id: &str,
        source: Source,
        tier: Option<Tier>,
    ) -> rusqlite::Result<Scrape> {
        self.db.connection().query_row(
            "INSERT INTO scrapes (id, run_id, lead_id, source, tier, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING *",
            params![new_id(), run_id, lead_id, source, tier, now()],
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

    /// Records what Apify charged for a scrape, in US dollars, whether it succeeded or not: a
    /// failed actor run may still have charged its start.
    pub fn charge(&self, id: &str, cost_usd: f64) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE scrapes SET cost_usd = ?2 WHERE id = ?1",
            params![id, cost_usd],
        )?;
        Ok(())
    }

    /// What each scrape started at or after `since` (milliseconds) was charged, as (its run's
    /// id, US dollars), oldest first; scrapes without a cost are left out.
    pub fn charges_since(&self, since: i64) -> rusqlite::Result<Vec<(String, f64)>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT run_id, cost_usd FROM scrapes
             WHERE started_at >= ?1 AND cost_usd IS NOT NULL
             ORDER BY started_at, rowid",
        )?;
        let rows = statement.query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// What each scrape started at or after `since` (milliseconds) cost, for its lead, oldest
    /// first: its own charge, or for the scrapes of a run that asked about every lead at once,
    /// an even share of what that run's source cost (models::usage), the only cost Apify gave
    /// for it. Scrapes with neither, as before Apify reported costs, are left out.
    ///
    /// For example, a run that asked about 4 leads' posts at once for $0.40 gives each of its 4
    /// posts scrapes $0.10; a lead checked on its own for $0.002 gives $0.002.
    pub fn lead_charges_since(&self, since: i64) -> rusqlite::Result<Vec<Charge>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT lead_id, started_at, usd FROM (
                 SELECT scrapes.lead_id, scrapes.started_at, scrapes.rowid,
                     coalesce(
                         scrapes.cost_usd,
                         usage.cost_usd / (
                             SELECT count(*) FROM scrapes AS same
                             WHERE same.run_id = scrapes.run_id AND same.source = scrapes.source
                         )
                     ) AS usd
                 FROM scrapes
                 LEFT JOIN usage
                     ON usage.run_id = scrapes.run_id AND usage.source = scrapes.source
                 WHERE scrapes.started_at >= ?1
             )
             WHERE usd IS NOT NULL
             ORDER BY started_at, rowid",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok(Charge {
                lead_id: row.get("lead_id")?,
                at: row.get("started_at")?,
                usd: row.get("usd")?,
            })
        })?;
        rows.collect()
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

    /// A run's scrapes, in the order they started.
    pub fn for_run(&self, run_id: &str) -> rusqlite::Result<Vec<Scrape>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM scrapes WHERE run_id = ?1 ORDER BY started_at, rowid")?;
        let rows = statement.query_map([run_id], Scrape::from_row)?;
        rows.collect()
    }

    /// A page of [`Self::for_run`]: up to `limit`, from the scrape `from` on (the first when
    /// `None`), and the scrape the next page starts at; `None` after the last. Paged by a scrape
    /// rather than an offset, as `Proposals::page`; an unknown `from` gives an empty page.
    pub fn page_for_run(
        &self,
        run_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> rusqlite::Result<(Vec<Scrape>, Option<String>)> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM scrapes WHERE run_id = ?1
               AND (?2 IS NULL OR (started_at, rowid) >= (
                     SELECT start.started_at, start.rowid FROM scrapes AS start
                     WHERE start.id = ?2))
             ORDER BY started_at, rowid
             LIMIT ?3",
        )?;
        // One more than the page holds: if it comes back, it is where the next page starts.
        let rows = statement.query_map(
            params![run_id, from, limit.saturating_add(1)],
            Scrape::from_row,
        )?;
        let mut scrapes = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = scrapes.get(size).map(|scrape| scrape.id.clone());
        scrapes.truncate(size);
        Ok((scrapes, next))
    }

    /// The scrapes started at or after `since` (milliseconds) that recorded their lead's tier:
    /// the checks of runs since runs checked leads by tier, oldest first. What the budget's
    /// coverage counts (src/coverage.rs).
    pub fn tiered_since(&self, since: i64) -> rusqlite::Result<Vec<Scrape>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM scrapes WHERE started_at >= ?1 AND tier IS NOT NULL
             ORDER BY started_at, rowid",
        )?;
        let rows = statement.query_map([since], Scrape::from_row)?;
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
    fn reads_what_the_scrapes_since_a_moment_were_charged() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        let charged = |since| -> Vec<f64> {
            db.scrapes()
                .charges_since(since)
                .unwrap()
                .into_iter()
                .map(|(_, usd)| usd)
                .collect()
        };
        assert!(charged(0).is_empty());

        let posts = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Posts)
            .unwrap();
        db.scrapes().charge(&posts.id, 0.002).unwrap();
        // A failed scrape counts too: Apify may have charged its start.
        let comments = db
            .scrapes()
            .start(&run_id, &lead_id, Source::Comments)
            .unwrap();
        db.scrapes().fail(&comments.id, "402").unwrap();
        db.scrapes().charge(&comments.id, 0.001).unwrap();

        // A scrape not charged yet is left out.
        db.scrapes()
            .start(&run_id, &lead_id, Source::Reactions)
            .unwrap();

        assert_eq!(charged(0), [0.002, 0.001]);
        assert!(charged(comments.started_at + 1).is_empty());
    }

    #[test]
    fn charges_each_lead_its_check_or_its_share_of_a_run_asked_about_every_lead() {
        use crate::models::usage::Spent;

        let db = Database::open_in_memory().unwrap();
        // A run that asked about Jane's and Omar's posts at once, for $0.40; its comments
        // source, which Apify gave no cost for, is left out.
        let (shared, jane) = setup(&db);
        let omar = db.leads().add("linkedin.com/in/omar").unwrap().unwrap().id;
        for lead in [&jane, &omar] {
            for source in [Source::Posts, Source::Comments] {
                db.scrapes().start(&shared, lead, source).unwrap();
            }
        }
        let spent = Spent {
            leads: 2,
            active: 1,
            budget: 100,
            returned: 4,
            cost_usd: Some(0.40),
        };
        db.usage().record(&shared, Source::Posts, spent).unwrap();
        // A run that checked Jane alone, for $0.002.
        let own = db.runs().start(None).unwrap().id;
        let check = db.scrapes().start(&own, &jane, Source::Posts).unwrap();
        db.scrapes().charge(&check.id, 0.002).unwrap();

        let charges: Vec<(String, f64)> = db
            .scrapes()
            .lead_charges_since(0)
            .unwrap()
            .into_iter()
            .map(|charge| (charge.lead_id, charge.usd))
            .collect();

        assert_eq!(
            charges,
            [(jane.clone(), 0.20), (omar, 0.20), (jane, 0.002)],
            "the shared run split evenly, then the check of its own"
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
    fn pages_a_runs_scrapes_in_the_order_they_started() {
        let db = Database::open_in_memory().unwrap();
        let (run_id, lead_id) = setup(&db);
        let ids: Vec<String> = Source::ALL
            .into_iter()
            .map(|source| db.scrapes().start(&run_id, &lead_id, source).unwrap().id)
            .collect();
        let page = |from: Option<&str>| {
            let (scrapes, next) = db.scrapes().page_for_run(&run_id, from, 1).unwrap();
            let got: Vec<String> = scrapes.into_iter().map(|scrape| scrape.id).collect();
            (got, next)
        };

        assert_eq!(page(None), (ids[..1].to_vec(), Some(ids[1].clone())));
        assert_eq!(page(Some(&ids[1])), (ids[1..].to_vec(), None));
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
