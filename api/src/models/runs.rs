//! An org's runs: one pass over its leads, at a schedule slot or on demand, run by one member's
//! desktop, at most one at a time per org. See migrations/0003_collection.sql.
//!
//! A run is held by a lease (`lease_until`), which each scrape its desktop reports pushes back,
//! noting when it was heard (`heard_at`). A run whose lease ran out was cut short: the next route
//! to read the runs ends it at `heard_at` (`end_expired`), its scrapes still running failed as
//! interrupted, its status from its scrapes.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::priority::DORMANT_MS;
use xsocial_core::runs::{MAX_ATTEMPTS, RETRY_AFTER_MS, Status, Trigger};
use xsocial_core::stages::stage::Stage;

use super::{Db, json, ms, optional};

pub struct Runs<'a> {
    pub(super) db: &'a Db,
}

/// How long a run stays held after its desktop was last heard from: its desktop holds it every
/// minute while it runs (`POST …/runs/<id>/lease`), besides each scrape it reports, so a run
/// silent for 5 minutes was cut short (the app quit, the computer slept or went offline). Heard
/// at 22:41, held until 22:46.
pub const LEASE_MS: i64 = 5 * 60 * 1000;

/// A run, as the desktop's `Run` (desktop/src-tauri/src/models/runs.rs), with who runs it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    /// The member whose desktop runs it.
    pub started_by: String,
    pub trigger: Trigger,
    pub slot: Option<String>,
    pub status: Status,
    pub planned: Option<i64>,
    pub planned_tiers: Option<Tiers>,
    pub started_at: i64,
    /// When its desktop was last heard from: its start, a report or a hold (every minute while
    /// it runs). A run under way not heard from for minutes is stuck on a computer that slept or
    /// quit, and ends with its lease.
    pub heard_at: i64,
    pub finished_at: Option<i64>,
}

/// What a run spent on Apify, in US dollars.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    pub run_id: String,
    pub started_by: String,
    pub started_at: i64,
    pub spent_usd: f64,
}

/// How many leads a run planned to check in each tier.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tiers {
    pub fresh: u32,
    pub active: u32,
    pub quiet: u32,
    pub dormant: u32,
}

/// A run as D1 answers it: its tiers as JSON text.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    started_by: String,
    trigger: Trigger,
    slot: Option<String>,
    status: Status,
    planned: Option<i64>,
    planned_tiers: Option<String>,
    started_at: i64,
    heard_at: i64,
    finished_at: Option<i64>,
}

impl Row {
    fn run(self) -> worker::Result<Run> {
        let planned_tiers = self
            .planned_tiers
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|error| worker::Error::RustError(format!("a run's tiers: {error}")))?;
        Ok(Run {
            id: self.id,
            started_by: self.started_by,
            trigger: self.trigger,
            slot: self.slot,
            status: self.status,
            planned: self.planned,
            planned_tiers,
            started_at: self.started_at,
            heard_at: self.heard_at,
            finished_at: self.finished_at,
        })
    }
}

// `heard_at` is set on every run (migration 0043 filled those before it); its start stands in,
// should one have none.
const RUN: &str = "id, started_by AS startedBy, trigger, slot, status, planned,
                   planned_tiers AS plannedTiers, started_at AS startedAt,
                   coalesce(heard_at, started_at) AS heardAt, finished_at AS finishedAt";

/// A run's status from its scrapes, as an SQL expression on the `runs` row an `UPDATE` ends: as
/// the desktop's monitor::outcome does from its checks. Its scrapes still running are failed
/// first, so they count as failed.
///
/// | its scrapes                          | status      |
/// | ------------------------------------ | ----------- |
/// | none, or none failed                 | `succeeded` |
/// | none succeeded, some failed          | `failed`    |
/// | some of each (462 found, 3 cut off)  | `partial`   |
const OUTCOME: &str = "CASE
    WHEN NOT EXISTS (SELECT 1 FROM scrapes
                     WHERE scrapes.run_id = runs.id AND scrapes.status = 'failed')
        THEN 'succeeded'
    WHEN NOT EXISTS (SELECT 1 FROM scrapes
                     WHERE scrapes.run_id = runs.id AND scrapes.status = 'succeeded')
        THEN 'failed'
    ELSE 'partial' END";

/// Hears from `?1`'s run `?2`, if it is under way, at `?3`, holding it until `?4`.
const RENEW: &str = "UPDATE runs SET heard_at = ?3, lease_until = ?4
                     WHERE org_id = ?1 AND id = ?2 AND status = 'running'";

/// Fails the scrapes still running of `?1`'s runs whose lease ran out by `?2`, at the moment
/// their run was last heard from (or their own start, should it come after, or should their run
/// never have been heard from: SQLite's `max` of a null is null, which the CHECK refuses).
///
/// | scrape started | run heard | finished |
/// | -------------- | --------- | -------- |
/// | 1 000          | 2 000     | 2 000    |
/// | 3 000          | 2 000     | 3 000    |
/// | 1 000          | null      | 1 000    |
const END_EXPIRED_SCRAPES: &str = "UPDATE scrapes
    SET status = 'failed', error = 'interrupted: the run was cut short',
        finished_at = max(started_at, coalesce(
            (SELECT heard_at FROM runs WHERE runs.id = scrapes.run_id), started_at))
    WHERE org_id = ?1 AND status = 'running' AND run_id IN (
        SELECT id FROM runs WHERE org_id = ?1 AND status = 'running' AND lease_until <= ?2)";

/// Ends `?1`'s runs whose lease ran out by `?2`, when they were last heard from (at their start,
/// for one never heard from, as [`RUN`] reads it), each's status from its scrapes ([`OUTCOME`]):
/// after [`END_EXPIRED_SCRAPES`], so those cut off count as failed.
fn end_expired_runs() -> String {
    format!(
        "UPDATE runs SET finished_at = coalesce(heard_at, started_at), status = {OUTCOME}
         WHERE org_id = ?1 AND status = 'running' AND lease_until <= ?2"
    )
}

/// Ends `?1`'s run `?2` at `?3`, if it is under way, its status from its scrapes ([`OUTCOME`]).
fn finish_run() -> String {
    format!(
        "UPDATE runs SET finished_at = ?3, status = {OUTCOME}
         WHERE org_id = ?1 AND id = ?2 AND status = 'running'"
    )
}

/// A run about to start.
pub struct NewRun<'a> {
    pub id: &'a str,
    pub by: &'a str,
    /// The schedule slot, for a scheduled run.
    pub slot: Option<&'a str>,
    pub planned: Option<u32>,
    pub planned_tiers: Option<Tiers>,
}

/// One page of runs, the latest first, and the run the next page starts at.
#[derive(Debug, Serialize)]
pub struct Page {
    pub runs: Vec<Run>,
    pub next: Option<String>,
}

/// A lead a run may check, with what the desktop orders the run by (its `priority.rs`): when
/// its posts were last checked, its latest post, whether it was looked up, of its posts in the
/// last 60 days how many Claude judged high and medium and the tags it put on them, and its
/// stage.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadToCheck {
    pub lead_id: String,
    /// When its posts were last checked successfully; `None` for a lead never checked.
    pub checked_at: Option<i64>,
    /// When it last posted, of the posts collected; `None` for a lead with none.
    pub posted_at: Option<i64>,
    /// Whether its profile was looked up (name, headline, picture).
    pub looked_up: bool,
    /// How many of its posts of the last 60 days Claude judged high.
    pub high: u32,
    /// How many of its posts of the last 60 days Claude judged medium.
    pub medium: u32,
    /// The ids of the tags on its posts of the last 60 days, each once.
    pub tags: Vec<String>,
    /// Its stage (models/stages/stage.rs), which the order checks the leads before the
    /// connection first by; `None` until first decided.
    pub stage: Option<Stage>,
}

/// A [`LeadToCheck`] as D1 answers it: `looked_up` a 0 or 1, `tags` a JSON array as text.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeadToCheckRow {
    lead_id: String,
    checked_at: Option<i64>,
    posted_at: Option<i64>,
    looked_up: i64,
    high: u32,
    medium: u32,
    tags: String,
    stage: Option<Stage>,
}

impl Runs<'_> {
    /// Ends `org`'s runs whose lease ran out by `now`, as cut short, at the moment their desktop
    /// was last heard from: their scrapes still running fail, and each run's status comes from
    /// its scrapes ([`OUTCOME`]). Run before anything that reads or starts runs, so no run past
    /// its lease is ever taken to be under way.
    ///
    /// For a run heard last at 22:41 (lease until 22:56), with 462 scrapes succeeded and 3
    /// running, read at 08:00: the 3 fail, and the run ends `partial` at 22:41.
    pub fn end_expired(&self, org: &str, now: i64) -> worker::Result<Vec<D1PreparedStatement>> {
        Ok(vec![
            self.db
                .statement(END_EXPIRED_SCRAPES, &[D1Type::Text(org), ms(now)])?,
            self.db
                .statement(&end_expired_runs(), &[D1Type::Text(org), ms(now)])?,
        ])
    }

    /// Ends `org`'s runs whose lease ran out by `now`, as [`Self::end_expired`] does, and says
    /// how many it ended: the org's object, as its alarm rings at a lease's end (object.rs), tells
    /// the desktops when it ended one.
    pub async fn end_expired_now(&self, org: &str, now: i64) -> worker::Result<usize> {
        let results = self.db.batch_results(self.end_expired(org, now)?).await?;
        match results.last() {
            Some(runs) => super::changes(runs),
            None => Ok(0),
        }
    }

    /// When the lease of `org`'s run under way runs out, if one is: when the org's object wakes
    /// to end it, should its desktop go silent (object.rs, `arm`).
    pub async fn lease_until(&self, org: &str) -> worker::Result<Option<i64>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Leased {
            lease_until: i64,
        }
        let leased: Option<Leased> = self
            .db
            .statement(
                "SELECT lease_until AS leaseUntil FROM runs
                 WHERE org_id = ?1 AND status = 'running'",
                &[D1Type::Text(org)],
            )?
            .first(None)
            .await?;
        Ok(leased.map(|leased| leased.lease_until))
    }

    /// Starts `new` in `org` at `now`, unless another of its runs is under way, or, for a slot,
    /// unless the slot isn't due: it succeeded or partly succeeded already, was attempted
    /// [`MAX_ATTEMPTS`] times, or last less than [`RETRY_AFTER_MS`] ago (the desktop's
    /// schedule::is_due). All in one statement, so two desktops starting at once start one run.
    pub fn start(&self, org: &str, new: &NewRun, now: i64) -> worker::Result<D1PreparedStatement> {
        let tiers = new.planned_tiers.as_ref().map(json).transpose()?;
        let trigger = match new.slot {
            Some(_) => Trigger::Scheduled,
            None => Trigger::Manual,
        };
        self.db.statement(
            &format!(
                "INSERT INTO runs (id, org_id, started_by, trigger, slot, status, planned,
                                   planned_tiers, started_at, heard_at, lease_until)
                 SELECT ?1, ?2, ?3, ?4, ?5, 'running', ?6, ?7, ?8, ?8, ?9
                 WHERE NOT EXISTS (SELECT 1 FROM runs WHERE org_id = ?2 AND status = 'running')
                   AND (?5 IS NULL OR (
                       NOT EXISTS (SELECT 1 FROM runs WHERE org_id = ?2 AND slot = ?5
                                   AND status IN ('succeeded', 'partial'))
                       AND (SELECT count(*) FROM runs WHERE org_id = ?2 AND slot = ?5) < {MAX_ATTEMPTS}
                       AND coalesce((SELECT max(started_at) FROM runs
                                     WHERE org_id = ?2 AND slot = ?5), 0) <= ?8 - {RETRY_AFTER_MS}))"
            ),
            &[
                D1Type::Text(new.id),
                D1Type::Text(org),
                D1Type::Text(new.by),
                D1Type::Text(trigger.as_str()),
                optional(new.slot),
                new.planned
                    .map_or(D1Type::Null, |planned| D1Type::Real(f64::from(planned))),
                optional(tiers.as_deref()),
                ms(now),
                ms(now + LEASE_MS),
            ],
        )
    }

    /// `org`'s run `id`.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Run>> {
        self.db
            .statement(
                &format!("SELECT {RUN} FROM runs WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first::<Row>(None)
            .await?
            .map(Row::run)
            .transpose()
    }

    /// `org`'s run under way, if one is (lease or not).
    pub async fn running(&self, org: &str) -> worker::Result<Option<Run>> {
        self.db
            .statement(
                &format!("SELECT {RUN} FROM runs WHERE org_id = ?1 AND status = 'running'"),
                &[D1Type::Text(org)],
            )?
            .first::<Row>(None)
            .await?
            .map(Row::run)
            .transpose()
    }

    /// `org`'s runs started since `since`, the oldest first, each with what Apify charged for it:
    /// its scrapes' costs, and for a run from before each scrape was charged, its sources'
    /// (`usage`). What the usage chart shows against the run budget.
    pub async fn spent_since(&self, org: &str, since: i64) -> worker::Result<Vec<Spent>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            id: String,
            started_by: String,
            started_at: i64,
            scrapes_usd: Option<f64>,
            usage_usd: Option<f64>,
        }
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT id, started_by AS startedBy, started_at AS startedAt,
                        (SELECT sum(cost_usd) FROM scrapes WHERE scrapes.run_id = runs.id)
                            AS scrapesUsd,
                        (SELECT sum(cost_usd) FROM usage WHERE usage.run_id = runs.id)
                            AS usageUsd
                 FROM runs WHERE org_id = ?1 AND started_at >= ?2
                 ORDER BY started_at, id",
                &[D1Type::Text(org), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| Spent {
                run_id: row.id,
                started_by: row.started_by,
                started_at: row.started_at,
                spent_usd: row.scrapes_usd.unwrap_or(0.0) + row.usage_usd.unwrap_or(0.0),
            })
            .collect())
    }

    /// `org`'s runs started since `since` that planned their leads by tier, the oldest first:
    /// what the budget's coverage reads.
    pub async fn planned_since(&self, org: &str, since: i64) -> worker::Result<Vec<Run>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {RUN} FROM runs
                     WHERE org_id = ?1 AND started_at >= ?2 AND planned_tiers IS NOT NULL
                     ORDER BY started_at, id"
                ),
                &[D1Type::Text(org), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::run).collect()
    }

    /// Up to `limit` of `org`'s runs, the latest first, from the run `from` on (the previous
    /// page's `next`; the first page when `None`). An unknown `from` gives an empty page.
    pub async fn page(&self, org: &str, from: Option<&str>, limit: usize) -> worker::Result<Page> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {RUN} FROM runs
                     WHERE org_id = ?1
                       AND (?2 IS NULL OR (started_at, id) <= (SELECT started_at, id FROM runs
                                                               WHERE org_id = ?1 AND id = ?2))
                     ORDER BY started_at DESC, id DESC LIMIT ?3"
                ),
                &[
                    D1Type::Text(org),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        let mut runs = rows
            .into_iter()
            .map(Row::run)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (runs.len() > limit)
            .then(|| runs.pop().map(|run| run.id))
            .flatten();
        Ok(Page { runs, next })
    }

    /// Hears from `org`'s run `id`, still under way, at `now`: its lease pushed back to `now` +
    /// [`LEASE_MS`] (heard at 22:41, held until 22:56).
    pub fn renew(&self, org: &str, id: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            RENEW,
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                ms(now),
                ms(now + LEASE_MS),
            ],
        )
    }

    /// Ends `org`'s run `id` at `now`, if it is under way: its scrapes still running fail, as
    /// the run ended first, and its status comes from its scrapes ([`OUTCOME`]).
    pub fn finish(
        &self,
        org: &str,
        id: &str,
        now: i64,
    ) -> worker::Result<Vec<D1PreparedStatement>> {
        Ok(vec![
            self.db.statement(
                "UPDATE scrapes SET status = 'failed', finished_at = ?3,
                                    error = 'interrupted: the run ended first'
                 WHERE org_id = ?1 AND run_id = ?2 AND status = 'running'",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?,
            self.db.statement(
                &finish_run(),
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?,
        ])
    }

    /// Lists the leads of `org` a run may check at `now`, in the order they were added, each with
    /// what the desktop orders the run by, its stage among it: an archived one is not checked
    /// until unarchived.
    pub async fn list_leads_to_check(
        &self,
        org: &str,
        now: i64,
    ) -> worker::Result<Vec<LeadToCheck>> {
        // Posts count for a lead's importance and tags from this moment on: 60 days back.
        let posts_count_since = now - DORMANT_MS;
        let candidate_rows: Vec<LeadToCheckRow> = self
            .db
            .statement(
                "SELECT leads.id AS leadId,
                     (SELECT max(started_at) FROM scrapes
                      WHERE scrapes.lead_id = leads.id AND source = 'posts'
                        AND status = 'succeeded') AS checkedAt,
                     (SELECT max(coalesce(occurred_at, created_at)) FROM activities
                      WHERE activities.lead_id = leads.id AND kind = 'post') AS postedAt,
                     leads.looked_up_at IS NOT NULL AS lookedUp,
                     (SELECT count(*) FROM activities
                      WHERE activities.lead_id = leads.id AND kind = 'post'
                        AND importance = 'high'
                        AND coalesce(occurred_at, created_at) >= ?2) AS high,
                     (SELECT count(*) FROM activities
                      WHERE activities.lead_id = leads.id AND kind = 'post'
                        AND importance = 'medium'
                        AND coalesce(occurred_at, created_at) >= ?2) AS medium,
                     (SELECT json_group_array(DISTINCT activity_tags.tag_id) FROM activity_tags
                      JOIN activities ON activities.id = activity_tags.activity_id
                      WHERE activities.lead_id = leads.id AND kind = 'post'
                        AND coalesce(occurred_at, created_at) >= ?2) AS tags,
                     (SELECT stages.stage FROM stages
                      WHERE stages.org_id = leads.org_id
                        AND stages.lead_id = leads.id) AS stage
                 FROM leads
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                   AND leads.archived_at IS NULL
                 ORDER BY leads.created_at, leads.id",
                &[D1Type::Text(org), ms(posts_count_since)],
            )?
            .all()
            .await?
            .results()?;
        candidate_rows
            .into_iter()
            .map(|candidate_row| {
                let tag_ids = serde_json::from_str(&candidate_row.tags)
                    .map_err(|error| worker::Error::RustError(format!("a lead's tags: {error}")))?;
                Ok(LeadToCheck {
                    lead_id: candidate_row.lead_id,
                    checked_at: candidate_row.checked_at,
                    posted_at: candidate_row.posted_at,
                    looked_up: candidate_row.looked_up != 0,
                    high: candidate_row.high,
                    medium: candidate_row.medium,
                    tags: tag_ids,
                    stage: candidate_row.stage,
                })
            })
            .collect()
    }
}

/// The statements ending runs, run on an in-memory SQLite (the engine D1 runs) with every
/// migration applied: D1 itself is only reached over HTTP (tests/collection.rs), where a lease
/// can't be waited out.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use rusqlite::{Connection, params};

    use super::*;

    /// Jane's run "r" at Acme, started at 1 000, last heard at 2 000.
    const STARTED: i64 = 1_000;
    const HEARD: i64 = 2_000;
    /// When its lease runs out: 15 minutes after it was heard.
    const LEASE_UNTIL: i64 = HEARD + LEASE_MS;

    /// Acme, with Jane, her lead "l" and her run "r", under way, and globex's run "g", under way
    /// with the same lease.
    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.pragma_update(None, "foreign_keys", true).unwrap();
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        let mut files: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            db.execute_batch(&fs::read_to_string(file).unwrap())
                .unwrap();
        }
        db.execute_batch(&format!(
            "INSERT INTO users (id, email, password, created_at, updated_at)
             VALUES ('jane', 'jane@example.com',
                     '$argon2id$v=19$m=4096,t=1,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo', 1, 1);
             INSERT INTO orgs (id, name, created_at, updated_at) VALUES ('acme', 'Acme', 1, 1),
                                                                        ('globex', 'Globex', 1, 1);
             INSERT INTO leads (id, org_id, owner_id, linkedin_url, created_at, updated_at)
             VALUES ('l', 'acme', 'jane', 'https://www.linkedin.com/in/jane-doe', 1, 1);
             INSERT INTO runs (id, org_id, started_by, trigger, status, started_at, heard_at,
                               lease_until)
             VALUES ('r', 'acme', 'jane', 'manual', 'running', {STARTED}, {HEARD}, {LEASE_UNTIL}),
                    ('g', 'globex', 'jane', 'manual', 'running', {STARTED}, {HEARD},
                     {LEASE_UNTIL});"
        ))
        .unwrap();
        db
    }

    /// Adds to run "r" a scrape of `source` that `status`.
    fn scrape(db: &Connection, source: &str, status: &str) {
        let (found, error, finished) = match status {
            "succeeded" => (Some(3), None, Some(HEARD)),
            "failed" => (None, Some("Apify failed"), Some(HEARD)),
            _ => (None, None, None),
        };
        db.execute(
            "INSERT INTO scrapes (id, org_id, run_id, lead_id, source, status, found, added, error,
                                  started_at, finished_at)
             VALUES (?1, 'acme', 'r', 'l', ?1, ?2, ?3, ?3, ?4, ?5, ?6)",
            params![source, status, found, error, STARTED, finished],
        )
        .unwrap();
    }

    /// Ends Acme's runs past their lease at `now`, as `end_expired` does.
    fn end_expired_at(db: &Connection, now: i64) {
        db.execute(END_EXPIRED_SCRAPES, params!["acme", now])
            .unwrap();
        db.execute(&end_expired_runs(), params!["acme", now])
            .unwrap();
    }

    /// A run's status and when it finished.
    fn run(db: &Connection, id: &str) -> (String, Option<i64>) {
        db.query_row(
            "SELECT status, finished_at FROM runs WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    /// A scrape's status, error and when it finished.
    fn scrape_of(db: &Connection, source: &str) -> (String, Option<String>, Option<i64>) {
        db.query_row(
            "SELECT status, error, finished_at FROM scrapes WHERE id = ?1",
            [source],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    }

    // The prod run of 25 Oct: some of its checks reported, one was cut off as its desktop went
    // silent. Read the next morning, it ended when last heard, partly failed.
    #[test]
    fn ends_a_run_past_its_lease_when_last_heard() {
        let db = database();
        scrape(&db, "posts", "succeeded");
        scrape(&db, "comments", "running");

        end_expired_at(&db, LEASE_UNTIL + 10 * 60 * 60 * 1000);

        assert_eq!(run(&db, "r"), ("partial".to_string(), Some(HEARD)));
        assert_eq!(
            scrape_of(&db, "comments"),
            (
                "failed".to_string(),
                Some("interrupted: the run was cut short".to_string()),
                Some(HEARD)
            )
        );
        assert_eq!(scrape_of(&db, "posts").0, "succeeded");
        assert_eq!(
            run(&db, "g"),
            ("running".to_string(), None),
            "another org's"
        );
    }

    // A run never heard from (`heard_at` null, as a local database kept one from 13 Nov) still
    // ends past its lease: at its start, and its scrapes still running at theirs, rather than at
    // no moment at all, which the CHECK refused and the org's alarm threw on at every ring.
    #[test]
    fn ends_a_run_never_heard_from_at_its_start() {
        let db = database();
        db.execute("UPDATE runs SET heard_at = NULL WHERE id = 'r'", [])
            .unwrap();
        scrape(&db, "comments", "running");

        end_expired_at(&db, LEASE_UNTIL + 1);

        assert_eq!(run(&db, "r"), ("failed".to_string(), Some(STARTED)));
        assert_eq!(scrape_of(&db, "comments").2, Some(STARTED));
    }

    // Its status comes from its scrapes, as a finished run's does.
    #[test]
    fn ends_an_expired_run_as_its_scrapes_went() {
        let cases: [(&[&str], &str); 4] = [
            (&[], "succeeded"),
            (&["succeeded"], "succeeded"),
            (&["running"], "failed"),
            (&["succeeded", "failed"], "partial"),
        ];
        for (statuses, ended) in cases {
            let db = database();
            for (source, status) in ["posts", "comments"].iter().zip(statuses) {
                scrape(&db, source, status);
            }

            end_expired_at(&db, LEASE_UNTIL);

            assert_eq!(run(&db, "r").0, ended, "{statuses:?}");
        }
    }

    // A run under its lease is under way, however long since it started.
    #[test]
    fn leaves_a_run_under_its_lease() {
        let db = database();
        scrape(&db, "posts", "running");

        end_expired_at(&db, LEASE_UNTIL - 1);

        assert_eq!(run(&db, "r"), ("running".to_string(), None));
        assert_eq!(scrape_of(&db, "posts").0, "running");
    }

    // Hearing from a run holds it a lease longer, and an expired run then ends at the new moment.
    #[test]
    fn holds_a_run_a_lease_from_when_it_was_last_heard() {
        let db = database();
        let later = HEARD + 5 * 60 * 1000;
        db.execute(RENEW, params!["acme", "r", later, later + LEASE_MS])
            .unwrap();

        end_expired_at(&db, LEASE_UNTIL);
        assert_eq!(run(&db, "r").0, "running");

        end_expired_at(&db, later + LEASE_MS);
        assert_eq!(run(&db, "r"), ("succeeded".to_string(), Some(later)));
    }

    // Finishing a run reads its outcome the same way, at the moment it is finished.
    #[test]
    fn finishes_a_run_as_its_scrapes_went() {
        let db = database();
        scrape(&db, "posts", "succeeded");
        scrape(&db, "comments", "failed");

        db.execute(&finish_run(), params!["acme", "r", 3_000])
            .unwrap();

        assert_eq!(run(&db, "r"), ("partial".to_string(), Some(3_000)));
    }
}
