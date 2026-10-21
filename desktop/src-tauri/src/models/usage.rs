//! Usage: what one source of one run cost on Apify, when a run asked about every lead at once.
//! Runs now check each lead on its own and record the cost on its scrape (models::scrapes), so
//! no new rows are written; the usage chart (src/budget.rs) still counts what the runs before
//! spent from these.

use crate::db::Database;
#[cfg(test)]
use crate::models::scrapes::Source;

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
    pub fn record(&self, run_id: &str, source: Source, spent: Spent) -> rusqlite::Result<()> {
        use crate::db::{new_id, now};
        use rusqlite::params;

        self.db.connection().execute(
            "INSERT INTO usage (id, run_id, source, leads, active, budget, returned, cost_usd,
                created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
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
        )?;
        Ok(())
    }

    /// What each row recorded at or after `since` (milliseconds) was charged, as (its run's id,
    /// US dollars), oldest first; rows Apify did not say a cost for are left out.
    pub fn charges_since(&self, since: i64) -> rusqlite::Result<Vec<(String, f64)>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT run_id, cost_usd FROM usage
             WHERE created_at >= ?1 AND cost_usd IS NOT NULL
             ORDER BY created_at, rowid",
        )?;
        let rows = statement.query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::now;

    fn spent(cost_usd: Option<f64>) -> Spent {
        Spent {
            leads: 10,
            active: 3,
            budget: 100,
            returned: 6,
            cost_usd,
        }
    }

    #[test]
    fn reads_what_the_runs_before_were_charged() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();
        db.usage()
            .record(&run.id, Source::Posts, spent(Some(0.012)))
            .unwrap();
        // Apify did not say: left out.
        db.usage()
            .record(&run.id, Source::Comments, spent(None))
            .unwrap();

        let charges = db.usage().charges_since(0).unwrap();

        let costs: Vec<f64> = charges.iter().map(|(_, usd)| *usd).collect();
        assert_eq!(costs, [0.012]);
        assert!(db.usage().charges_since(now() + 1_000).unwrap().is_empty());
    }

    #[test]
    fn records_a_source_once_per_run() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();
        db.usage()
            .record(&run.id, Source::Posts, spent(None))
            .unwrap();

        assert!(
            db.usage()
                .record(&run.id, Source::Posts, spent(None))
                .is_err()
        );
    }
}
