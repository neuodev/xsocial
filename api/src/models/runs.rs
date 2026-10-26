//! An org's runs: one pass over its leads, at a schedule slot or on demand, run by one member's
//! desktop, at most one at a time per org. See migrations/0003_collection.sql.
//!
//! A run is held by a lease (`lease_until`), which each scrape its desktop reports pushes back. A
//! run whose lease ran out was cut short; the next run to start fails it, and its scrapes still
//! running, as interrupted.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::priority::DORMANT_MS;
use xsocial_core::runs::{MAX_ATTEMPTS, RETRY_AFTER_MS, Status, Trigger};

use super::{Db, json, ms, optional};

pub struct Runs<'a> {
    pub(super) db: &'a Db,
}

/// How long a run stays held after its desktop last reported: a scrape takes a few minutes on
/// Apify at most, so a run silent for longer was cut short.
pub const LEASE_MS: i64 = 15 * 60 * 1000;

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
            finished_at: self.finished_at,
        })
    }
}

const RUN: &str = "id, started_by AS startedBy, trigger, slot, status, planned,
                   planned_tiers AS plannedTiers, started_at AS startedAt,
                   finished_at AS finishedAt";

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

/// A lead as a run plans its checks, as the desktop's `priority::Candidate`: when its posts
/// were last checked, its latest post, whether it was looked up, and of its posts in the last
/// 60 days, how many Claude judged high and medium, and the tags it put on them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub lead_id: String,
    pub checked_at: Option<i64>,
    pub posted_at: Option<i64>,
    pub looked_up: bool,
    pub high: u32,
    pub medium: u32,
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CandidateRow {
    lead_id: String,
    checked_at: Option<i64>,
    posted_at: Option<i64>,
    looked_up: i64,
    high: u32,
    medium: u32,
    tags: String,
}

impl Runs<'_> {
    /// Fails `org`'s runs whose lease ran out by `now`, and their scrapes still running, as cut
    /// short: run before starting another.
    pub fn fail_expired(&self, org: &str, now: i64) -> worker::Result<Vec<D1PreparedStatement>> {
        Ok(vec![
            self.db.statement(
                "UPDATE scrapes SET status = 'failed', finished_at = ?2,
                                    error = 'interrupted: the run was cut short'
                 WHERE status = 'running' AND run_id IN (
                     SELECT id FROM runs
                     WHERE org_id = ?1 AND status = 'running' AND lease_until <= ?2)",
                &[D1Type::Text(org), ms(now)],
            )?,
            self.db.statement(
                "UPDATE runs SET status = 'failed', finished_at = ?2
                 WHERE org_id = ?1 AND status = 'running' AND lease_until <= ?2",
                &[D1Type::Text(org), ms(now)],
            )?,
        ])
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
                                   planned_tiers, started_at, lease_until)
                 SELECT ?1, ?2, ?3, ?4, ?5, 'running', ?6, ?7, ?8, ?9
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

    /// Pushes back the lease of `org`'s run `id`, still under way, to `now` + [`LEASE_MS`].
    pub fn renew(&self, org: &str, id: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE runs SET lease_until = ?3 WHERE org_id = ?1 AND id = ?2 AND status = 'running'",
            &[D1Type::Text(org), D1Type::Text(id), ms(now + LEASE_MS)],
        )
    }

    /// Ends `org`'s run `id` at `now`, if it is under way: its scrapes still running fail, as
    /// the run ended first, and its status comes from its scrapes, as the desktop's
    /// monitor::outcome does from its checks:
    ///
    /// | its scrapes                          | status      |
    /// | ------------------------------------ | ----------- |
    /// | none, or none failed                 | `succeeded` |
    /// | none succeeded, some failed          | `failed`    |
    /// | some of each                         | `partial`   |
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
                "UPDATE runs SET finished_at = ?3, status = CASE
                     WHEN NOT EXISTS (SELECT 1 FROM scrapes WHERE run_id = ?2 AND status = 'failed')
                         THEN 'succeeded'
                     WHEN NOT EXISTS (SELECT 1 FROM scrapes
                                      WHERE run_id = ?2 AND status = 'succeeded')
                         THEN 'failed'
                     ELSE 'partial' END
                 WHERE org_id = ?1 AND id = ?2 AND status = 'running'",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?,
        ])
    }

    /// `org`'s leads on the list as a run plans them at `now`, in the order they were added: an
    /// archived one is not checked until unarchived.
    pub async fn candidates(&self, org: &str, now: i64) -> worker::Result<Vec<Candidate>> {
        let rows: Vec<CandidateRow> = self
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
                        AND coalesce(occurred_at, created_at) >= ?2) AS tags
                 FROM leads
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                   AND leads.archived_at IS NULL
                 ORDER BY leads.created_at, leads.id",
                &[D1Type::Text(org), ms(now - DORMANT_MS)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter()
            .map(|row| {
                let tags = serde_json::from_str(&row.tags)
                    .map_err(|error| worker::Error::RustError(format!("a lead's tags: {error}")))?;
                Ok(Candidate {
                    lead_id: row.lead_id,
                    checked_at: row.checked_at,
                    posted_at: row.posted_at,
                    looked_up: row.looked_up != 0,
                    high: row.high,
                    medium: row.medium,
                    tags,
                })
            })
            .collect()
    }
}
