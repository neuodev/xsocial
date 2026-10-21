//! Monitor runs: one pass over every lead, at a schedule slot or on demand.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::text_enum;
use crate::priority::Tiers;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The 8am or 1pm schedule.
    Scheduled,
    /// The "Run now" button.
    Manual,
}

text_enum!(Trigger {
    Scheduled => "scheduled",
    Manual => "manual",
});

/// Where a run is. `Partial`: some of its scrapes failed and the rest succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Succeeded,
    Partial,
    Failed,
}

text_enum!(Status {
    Running => "running",
    Succeeded => "succeeded",
    Partial => "partial",
    Failed => "failed",
});

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub trigger: Trigger,
    /// The schedule slot it covers, as local wall-clock time ("2026-10-10T08:00"); `None` for a
    /// manual run.
    pub slot: Option<String>,
    pub status: Status,
    /// How many leads it set out to check: every lead on the list when it started. It checks
    /// them in order until its budget is spent, so those it did not reach are this less its
    /// scrapes of posts. `None` for the runs before runs checked leads one by one.
    pub planned: Option<i64>,
    /// Those leads by the tier each was in (src/priority.rs), adding up to `planned`; `None` for
    /// the runs before runs recorded it.
    pub planned_tiers: Option<Tiers>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

impl Run {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let planned_tiers: Option<String> = row.get("planned_tiers")?;
        Ok(Self {
            id: row.get("id")?,
            trigger: row.get("trigger")?,
            slot: row.get("slot")?,
            status: row.get("status")?,
            planned: row.get("planned")?,
            planned_tiers: planned_tiers
                .map(|json| serde_json::from_str(&json))
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?,
            started_at: row.get("started_at")?,
            finished_at: row.get("finished_at")?,
        })
    }
}

pub struct Runs<'a> {
    db: &'a Database,
}

impl<'a> Runs<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Starts a run: a scheduled one for `Some(slot)`, a manual one for `None`.
    pub fn start(&self, slot: Option<&str>) -> rusqlite::Result<Run> {
        let trigger = match slot {
            Some(_) => Trigger::Scheduled,
            None => Trigger::Manual,
        };
        self.db.connection().query_row(
            "INSERT INTO runs (id, trigger, slot, started_at) VALUES (?1, ?2, ?3, ?4) RETURNING *",
            params![new_id(), trigger, slot, now()],
            Run::from_row,
        )
    }

    /// Records how many leads of each tier the run sets out to check, once it has ordered them,
    /// and their total.
    pub fn set_planned(&self, id: &str, tiers: Tiers) -> rusqlite::Result<()> {
        let json = serde_json::to_string(&tiers)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        self.db.connection().execute(
            "UPDATE runs SET planned = ?2, planned_tiers = ?3 WHERE id = ?1",
            params![id, tiers.total(), json],
        )?;
        Ok(())
    }

    /// Ends a running run with its outcome. False when no running run has this id (it already
    /// finished).
    pub fn finish(&self, id: &str, status: Status) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE runs SET status = ?2, finished_at = ?3 WHERE id = ?1 AND status = 'running'",
            params![id, status, now()],
        )?;
        Ok(changed == 1)
    }

    /// Fails every run still marked running. Called at launch: a run left running then was cut
    /// short when the app quit or crashed, and would otherwise stay "running" for ever and stop
    /// the scheduler from starting another. Returns how many it failed.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE runs SET status = 'failed', finished_at = ?1 WHERE status = 'running'",
            [now()],
        )
    }

    /// The run with this id; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Run>> {
        self.db
            .connection()
            .query_row("SELECT * FROM runs WHERE id = ?1", [id], Run::from_row)
            .optional()
    }

    /// The run in progress, if any.
    pub fn running(&self) -> rusqlite::Result<Option<Run>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM runs WHERE status = 'running' ORDER BY started_at DESC LIMIT 1",
                [],
                Run::from_row,
            )
            .optional()
    }

    /// The runs of one schedule slot, oldest first: none until the scheduler has tried it, and
    /// more than one when an attempt failed and was retried.
    pub fn for_slot(&self, slot: &str) -> rusqlite::Result<Vec<Run>> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM runs WHERE slot = ?1 ORDER BY started_at, rowid")?;
        let rows = statement.query_map([slot], Run::from_row)?;
        rows.collect()
    }

    /// The latest `limit` runs, newest first.
    pub fn recent(&self, limit: u32) -> rusqlite::Result<Vec<Run>> {
        Ok(self.page(None, limit)?.0)
    }

    /// A page of the runs, the latest first: up to `limit`, from the run `from` on (the latest
    /// when `None`), and the run the next page starts at; `None` after the last. Paged by a run
    /// rather than an offset, as `Proposals::page`, so a run starting meanwhile does not shift the
    /// next page; an unknown `from` gives an empty page.
    pub fn page(
        &self,
        from: Option<&str>,
        limit: u32,
    ) -> rusqlite::Result<(Vec<Run>, Option<String>)> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM runs
             WHERE ?1 IS NULL OR (started_at, rowid) <= (
                 SELECT start.started_at, start.rowid FROM runs AS start WHERE start.id = ?1)
             ORDER BY started_at DESC, rowid DESC
             LIMIT ?2",
        )?;
        // One more than the page holds: if it comes back, it is where the next page starts.
        let rows = statement.query_map(params![from, limit.saturating_add(1)], Run::from_row)?;
        let mut runs = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = runs.get(size).map(|run| run.id.clone());
        runs.truncate(size);
        Ok((runs, next))
    }

    /// The runs started at or after `since` (milliseconds), oldest first: what the usage chart
    /// shows each run's spending for (src/budget.rs).
    pub fn since(&self, since: i64) -> rusqlite::Result<Vec<Run>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM runs WHERE started_at >= ?1 ORDER BY started_at, rowid")?;
        let rows = statement.query_map([since], Run::from_row)?;
        rows.collect()
    }

    /// The runs started at or after `since` (milliseconds) that recorded how many leads of each
    /// tier they planned, oldest first. What the budget's coverage counts (src/coverage.rs).
    pub fn planned_since(&self, since: i64) -> rusqlite::Result<Vec<Run>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM runs WHERE started_at >= ?1 AND planned_tiers IS NOT NULL
             ORDER BY started_at, rowid",
        )?;
        let rows = statement.query_map([since], Run::from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    const SLOT: &str = "2026-10-10T08:00";

    #[test]
    fn starts_scheduled_and_manual_runs() {
        let db = Database::open_in_memory().unwrap();

        let scheduled = db.runs().start(Some(SLOT)).unwrap();
        let manual = db.runs().start(None).unwrap();

        assert_eq!(scheduled.trigger, Trigger::Scheduled);
        assert_eq!(scheduled.slot.as_deref(), Some(SLOT));
        assert_eq!(scheduled.status, Status::Running);
        assert_eq!(scheduled.finished_at, None);
        assert_eq!(manual.trigger, Trigger::Manual);
        assert_eq!(manual.slot, None);
    }

    #[test]
    fn finishes_a_run_once() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();

        assert!(db.runs().finish(&run.id, Status::Partial).unwrap());
        assert!(!db.runs().finish(&run.id, Status::Failed).unwrap());

        let finished = db.runs().get(&run.id).unwrap().unwrap();
        assert_eq!(finished.status, Status::Partial);
        assert!(finished.finished_at.is_some());
        assert_eq!(db.runs().get("nope").unwrap(), None);
    }

    #[test]
    fn knows_the_run_in_progress() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.runs().running().unwrap(), None);

        let run = db.runs().start(None).unwrap();
        assert_eq!(db.runs().running().unwrap(), Some(run.clone()));

        db.runs().finish(&run.id, Status::Succeeded).unwrap();
        assert_eq!(db.runs().running().unwrap(), None);
    }

    #[test]
    fn fails_runs_interrupted_by_a_quit() {
        let db = Database::open_in_memory().unwrap();
        db.runs().start(Some(SLOT)).unwrap();
        db.runs().start(None).unwrap();

        assert_eq!(db.runs().fail_interrupted().unwrap(), 2);
        assert_eq!(db.runs().running().unwrap(), None);
        assert_eq!(db.runs().fail_interrupted().unwrap(), 0);
    }

    #[test]
    fn lists_the_runs_of_a_slot() {
        let db = Database::open_in_memory().unwrap();
        let first = db.runs().start(Some(SLOT)).unwrap();
        db.runs().finish(&first.id, Status::Failed).unwrap();
        let retry = db.runs().start(Some(SLOT)).unwrap();
        db.runs().start(Some("2026-10-10T13:00")).unwrap();
        db.runs().start(None).unwrap();

        let ids: Vec<String> = db
            .runs()
            .for_slot(SLOT)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();

        assert_eq!(ids, vec![first.id, retry.id]);
    }

    #[test]
    fn lists_recent_runs_newest_first() {
        let db = Database::open_in_memory().unwrap();
        let older = db.runs().start(None).unwrap();
        let newer = db.runs().start(None).unwrap();

        let ids: Vec<String> = db
            .runs()
            .recent(5)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();

        assert_eq!(ids, vec![newer.id.clone(), older.id.clone()]);

        // A page at a time: a run started meanwhile does not shift the next page.
        let (first, next) = db.runs().page(None, 1).unwrap();
        assert_eq!(first[0].id, newer.id);
        assert_eq!(next.as_deref(), Some(older.id.as_str()));
        db.runs().start(None).unwrap();
        let (second, next) = db.runs().page(Some(&older.id), 1).unwrap();
        assert_eq!((second[0].id.as_str(), next), (older.id.as_str(), None));
    }

    #[test]
    fn rejects_a_slot_that_is_not_a_local_time() {
        let db = Database::open_in_memory().unwrap();

        assert!(db.runs().start(Some("tomorrow morning")).is_err());
    }

    #[test]
    fn stores_enums_as_kebab_case_text() {
        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();

        let (trigger, status): (String, String) = db
            .connection()
            .query_row(
                "SELECT trigger, status FROM runs WHERE id = ?1",
                [&run.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();

        assert_eq!((trigger.as_str(), status.as_str()), ("manual", "running"));
    }

    #[test]
    fn refuses_text_that_is_no_enum_value() {
        use rusqlite::types::{FromSql, ValueRef};

        assert!(Trigger::column_result(ValueRef::Text(b"cron")).is_err());
        assert!(Status::column_result(ValueRef::Text(b"done")).is_err());
    }

    #[test]
    fn sends_enums_to_the_window_as_kebab_case_text() {
        assert_eq!(
            serde_json::to_string(&Status::Succeeded).unwrap(),
            r#""succeeded""#
        );
    }

    #[test]
    fn keeps_how_many_leads_of_each_tier_a_run_planned() {
        use crate::priority::{Tier, Tiers};

        let db = Database::open_in_memory().unwrap();
        let run = db.runs().start(None).unwrap();
        assert_eq!((run.planned, run.planned_tiers), (None, None));

        let tiers = Tiers::count([Tier::Fresh, Tier::Active, Tier::Active, Tier::Dormant]);
        db.runs().set_planned(&run.id, tiers).unwrap();

        let stored = db.runs().get(&run.id).unwrap().unwrap();
        assert_eq!(stored.planned, Some(4));
        assert_eq!(
            stored.planned_tiers,
            Some(Tiers {
                fresh: 1,
                active: 2,
                quiet: 0,
                dormant: 1
            })
        );
    }
}
