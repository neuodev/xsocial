//! A run's scrapes: one Apify actor run each, for one lead and one source of activity, which the
//! run's desktop starts, and then reports as failed or with what it found. See
//! migrations/0003_collection.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::priority::Tier;
use xsocial_core::scrapes::{Source, Status};

use super::{Db, changes, ms, optional};

pub struct Scrapes<'a> {
    pub(super) db: &'a Db,
}

/// A scrape, as the desktop's `Scrape` (desktop/src-tauri/src/models/scrapes.rs).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scrape {
    pub id: String,
    pub run_id: String,
    pub lead_id: String,
    pub source: Source,
    pub status: Status,
    pub apify_run_id: Option<String>,
    pub found: Option<i64>,
    pub added: Option<i64>,
    pub error: Option<String>,
    pub cost_usd: Option<f64>,
    pub tier: Option<Tier>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

const SCRAPE: &str = "id, run_id AS runId, lead_id AS leadId, source, status,
                      apify_run_id AS apifyRunId, found, added, error, cost_usd AS costUsd, tier,
                      started_at AS startedAt, finished_at AS finishedAt";

/// One page of a run's scrapes, in the order they started, and the scrape the next page starts
/// at.
#[derive(Debug, Serialize)]
pub struct Page {
    pub scrapes: Vec<Scrape>,
    pub next: Option<String>,
}

/// A run's checks of one tier and source, counted (see [`Scrapes::checks_since`]).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub run_id: String,
    pub tier: Tier,
    pub source: Source,
    pub scrapes: i64,
    pub leads: i64,
    /// How many of them Apify charged for.
    pub charged: i64,
    pub cost_usd: f64,
}

/// What Apify charged for checking one lead on one day, "2026-10-21" in the caller's time zone,
/// over how many checks.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Charge {
    pub lead_id: String,
    pub day: String,
    pub usd: f64,
    pub checks: i64,
}

/// What Apify charged for checking one lead, ever, and over how many checks: what its profile
/// shows ("$0.04 over 18 checks").
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadCost {
    /// The charges summed, in US dollars.
    pub usd: f64,
    /// The checks whose charge is known.
    pub checks: i64,
}

/// A scrape about to start.
pub struct NewScrape<'a> {
    pub id: &'a str,
    pub run: &'a str,
    pub lead: &'a str,
    pub source: Source,
    pub tier: Option<Tier>,
}

impl Scrapes<'_> {
    /// Starts `new` in `org` at `now`, only while its run is under way, and only once per lead
    /// and source in the run; whether it started.
    pub async fn start(&self, org: &str, new: &NewScrape<'_>, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "INSERT INTO scrapes (id, org_id, run_id, lead_id, source, status, tier, started_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, 'running', ?6, ?7
                 WHERE EXISTS (SELECT 1 FROM runs
                               WHERE org_id = ?2 AND id = ?3 AND status = 'running')
                 ON CONFLICT (run_id, lead_id, source) DO NOTHING",
                &[
                    D1Type::Text(new.id),
                    D1Type::Text(org),
                    D1Type::Text(new.run),
                    D1Type::Text(new.lead),
                    D1Type::Text(new.source.as_str()),
                    optional(new.tier.map(Tier::as_str)),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// `org`'s scrape `id`.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Scrape>> {
        self.db
            .statement(
                &format!("SELECT {SCRAPE} FROM scrapes WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Up to `limit` of `org`'s run `run`'s scrapes, in the order they started, from the scrape
    /// `from` on. An unknown `from` gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        run: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let mut scrapes: Vec<Scrape> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCRAPE} FROM scrapes
                     WHERE org_id = ?1 AND run_id = ?2
                       AND (?3 IS NULL OR (started_at, id) >= (SELECT started_at, id FROM scrapes
                                                               WHERE run_id = ?2 AND id = ?3))
                     ORDER BY started_at, id LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(run),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        let next = (scrapes.len() > limit)
            .then(|| scrapes.pop().map(|scrape| scrape.id))
            .flatten();
        Ok(Page { scrapes, next })
    }

    /// Records the Apify run that `org`'s scrape `id`, still running, became.
    pub fn started_on_apify(
        &self,
        org: &str,
        id: &str,
        apify_run: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE scrapes SET apify_run_id = ?3
             WHERE org_id = ?1 AND id = ?2 AND status = 'running'",
            &[D1Type::Text(org), D1Type::Text(id), D1Type::Text(apify_run)],
        )
    }

    /// Fails `org`'s scrape `id`, still running, at `now`, saying why, with what it cost.
    pub fn fail(
        &self,
        org: &str,
        id: &str,
        error: &str,
        cost_usd: Option<f64>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE scrapes SET status = 'failed', error = ?3, cost_usd = ?4, finished_at = ?5
             WHERE org_id = ?1 AND id = ?2 AND status = 'running'",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(error),
                cost_usd.map_or(D1Type::Null, D1Type::Real),
                ms(now),
            ],
        )
    }

    /// `org`'s checks since `since` that recorded their lead's tier, counted by run, tier and
    /// source: how many there were, of how many leads, how many Apify charged for, and for how
    /// much. What the budget's coverage reads: a run's posts checks per tier against its plan,
    /// and what a check costs in each tier.
    pub async fn checks_since(&self, org: &str, since: i64) -> worker::Result<Vec<Checks>> {
        self.db
            .statement(
                "SELECT run_id AS runId, tier, source, count(*) AS scrapes,
                        count(DISTINCT lead_id) AS leads, count(cost_usd) AS charged,
                        coalesce(sum(cost_usd), 0) AS costUsd
                 FROM scrapes
                 WHERE org_id = ?1 AND started_at >= ?2 AND tier IS NOT NULL
                 GROUP BY run_id, tier, source
                 ORDER BY min(started_at), run_id, tier, source",
                &[D1Type::Text(org), ms(since)],
            )?
            .all()
            .await?
            .results()
    }

    /// What Apify charged for checking each of `org`'s leads each day since `since`, the day
    /// taken `offset` milliseconds from UTC, and how many checks that was. A check from before
    /// each scrape was charged on its own takes its share of its source's charge for the run
    /// (`usage`, split evenly among the leads checked for it: $0.004 for 2 checks → $0.002 each).
    /// Checks with no charge known are left out.
    ///
    /// Each share (`shares`) is counted once per run and source, from the few `usage` rows, then
    /// joined to the scrapes: counting it again for every scrape read each run's scrapes once
    /// per scrape, 32 million rows for 28,000 scrapes, 6 seconds in which D1 answered nothing
    /// else.
    pub async fn charges_by_day(
        &self,
        org: &str,
        since: i64,
        offset: i64,
    ) -> worker::Result<Vec<Charge>> {
        self.db
            .statement(
                "WITH shares AS (
                     SELECT usage.run_id, usage.source, usage.cost_usd / count(*) AS usd
                     FROM usage
                     JOIN scrapes AS checked ON checked.run_id = usage.run_id
                                            AND checked.source = usage.source
                     WHERE usage.org_id = ?1 AND usage.cost_usd IS NOT NULL
                     GROUP BY usage.run_id, usage.source
                 )
                 SELECT lead_id AS leadId, date((started_at + ?3) / 1000, 'unixepoch') AS day,
                        sum(usd) AS usd, count(*) AS checks
                 FROM (
                     SELECT scrapes.lead_id, scrapes.started_at,
                            coalesce(scrapes.cost_usd, shares.usd) AS usd
                     FROM scrapes
                     LEFT JOIN shares ON shares.run_id = scrapes.run_id
                                     AND shares.source = scrapes.source
                     WHERE scrapes.org_id = ?1 AND scrapes.started_at >= ?2
                 )
                 WHERE usd IS NOT NULL
                 GROUP BY lead_id, day ORDER BY day, lead_id",
                &[D1Type::Text(org), ms(since), ms(offset)],
            )?
            .all()
            .await?
            .results()
    }

    /// What Apify charged for checking `org`'s lead `lead`, ever, as [`Self::charges_by_day`]
    /// counts each check: its own charge, or its share of its run's for the source. Read from the
    /// lead's own scrapes (`scrapes_lead`), and only the shares of the runs it was in: a few
    /// hundred rows, where the org's every charge by day was 100,000 for one lead's sum.
    ///
    /// | the lead's checks                                   | cost              |
    /// | --------------------------------------------------- | ----------------- |
    /// | $0.001, $0.002                                      | $0.003, 2 checks  |
    /// | one of a run charged $0.004 for its 2 posts checks  | $0.002, 1 check   |
    /// | one with no charge known                            | $0, 0 checks      |
    pub async fn lead_cost(&self, org: &str, lead: &str) -> worker::Result<LeadCost> {
        let cost: Option<LeadCost> = self
            .db
            .statement(
                "WITH lead_checks AS (
                     SELECT run_id, source, cost_usd FROM scrapes
                     WHERE org_id = ?1 AND lead_id = ?2
                 ),
                 shares AS (
                     SELECT usage.run_id, usage.source, usage.cost_usd / count(*) AS usd
                     FROM usage
                     JOIN scrapes AS checked ON checked.run_id = usage.run_id
                                            AND checked.source = usage.source
                     WHERE usage.org_id = ?1 AND usage.cost_usd IS NOT NULL
                       AND usage.run_id IN (SELECT run_id FROM lead_checks)
                     GROUP BY usage.run_id, usage.source
                 )
                 SELECT coalesce(sum(usd), 0) AS usd, count(usd) AS checks
                 FROM (
                     SELECT coalesce(lead_checks.cost_usd, shares.usd) AS usd
                     FROM lead_checks
                     LEFT JOIN shares ON shares.run_id = lead_checks.run_id
                                     AND shares.source = lead_checks.source
                 )",
                &[D1Type::Text(org), D1Type::Text(lead)],
            )?
            .first(None)
            .await?;
        cost.ok_or_else(|| worker::Error::RustError("a sum gave no row".into()))
    }

    /// Marks `org`'s scrape `id`, still running, succeeded at `now`: it found `found` of the
    /// lead's activities, for `cost_usd`. The new ones among them are those it found first, so
    /// stored with it: run after storing them, in the same batch.
    pub fn succeed(
        &self,
        org: &str,
        id: &str,
        found: usize,
        cost_usd: f64,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE scrapes SET status = 'succeeded', found = ?3, cost_usd = ?4, finished_at = ?5,
                                added = (SELECT count(*) FROM activities WHERE scrape_id = ?2)
             WHERE org_id = ?1 AND id = ?2 AND status = 'running'",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Real(found as f64),
                D1Type::Real(cost_usd),
                ms(now),
            ],
        )
    }
}
