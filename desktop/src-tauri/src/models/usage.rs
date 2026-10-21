//! Usage: what one source of one run cost on Apify, when a run asked about every lead at once;
//! the usage chart (src/budget.rs) reads them day by day. Runs now check each lead on its own
//! and record the cost on its scrape (models::scrapes), so no new rows are written.

use rusqlite::Row;

use crate::db::Database;
use crate::models::scrapes::Source;

/// What collecting one source in one run spent.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub run_id: String,
    pub source: Source,
    /// The leads it was collected for, and how many of them had at least one item.
    pub leads: i64,
    pub active: i64,
    /// The most items it was allowed, and how many Apify returned (and billed).
    pub budget: i64,
    pub returned: i64,
    /// What Apify charged, in US dollars; `None` when it did not say.
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}

impl Usage {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            run_id: row.get("run_id")?,
            source: row.get("source")?,
            leads: row.get("leads")?,
            active: row.get("active")?,
            budget: row.get("budget")?,
            returned: row.get("returned")?,
            cost_usd: row.get("cost_usd")?,
            created_at: row.get("created_at")?,
        })
    }

    /// Whether the budget cut it short: Apify returned as many items as it was allowed, so
    /// there were probably more.
    pub fn capped(&self) -> bool {
        self.returned >= self.budget
    }
}

/// What a finished source reports, before it is a row. Runs no longer write usage, as each
/// scrape carries its own cost; kept for the tests, which seed the usage of the runs before.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spent {
    pub leads: i64,
    pub active: i64,
    pub budget: i64,
    pub returned: i64,
    pub cost_usd: Option<f64>,
}

pub struct Usages<'a> {
    db: &'a Database,
}

impl<'a> Usages<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Records what collecting `source` in a run spent, once it is done. Only the tests do now:
    /// see [`Spent`].
    #[cfg(test)]
    pub fn record(&self, run_id: &str, source: Source, spent: Spent) -> rusqlite::Result<Usage> {
        use crate::db::{new_id, now};
        use rusqlite::params;

        self.db.connection().query_row(
            "INSERT INTO usage (id, run_id, source, leads, active, budget, returned, cost_usd,
                created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING *",
            params![
                new_id(),
                run_id,
                source,
                spent.leads,
                spent.active,
                spent.budget,
                spent.returned,
                spent.cost_usd,
                now(),
            ],
            Usage::from_row,
        )
    }

    /// Every row recorded at or after `since` (milliseconds), oldest first.
    pub fn since(&self, since: i64) -> rusqlite::Result<Vec<Usage>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM usage WHERE created_at >= ?1 ORDER BY created_at, rowid")?;
        let rows = statement.query_map([since], Usage::from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::now;

    fn spent(budget: i64, returned: i64) -> Spent {
        Spent {
            leads: 10,
            active: 3,
            budget,
            returned,
            cost_usd: Some(0.012),
        }
    }

    #[test]
    fn records_and_reads_what_a_run_spent() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();

        db.usage()
            .record(&run.id, Source::Posts, spent(100, 6))
            .unwrap();
        db.usage()
            .record(&run.id, Source::Comments, spent(20, 20))
            .unwrap();

        let rows = db.usage().since(0).unwrap();
        assert_eq!(rows.len(), 2);
        let [posts, comments] = rows.try_into().unwrap();
        assert_eq!((posts.source, posts.returned), (Source::Posts, 6));
        assert!(!posts.capped());
        assert!(comments.capped());
        assert_eq!(comments.cost_usd, Some(0.012));
        assert!(db.usage().since(now() + 1_000).unwrap().is_empty());
    }

    #[test]
    fn records_a_source_once_per_run() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();
        db.usage()
            .record(&run.id, Source::Posts, spent(100, 6))
            .unwrap();

        assert!(
            db.usage()
                .record(&run.id, Source::Posts, spent(100, 6))
                .is_err()
        );
    }
}
