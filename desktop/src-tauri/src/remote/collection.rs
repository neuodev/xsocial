//! The org's runs and their scrapes, on the API (api/src/collection.rs): what a run on this
//! desktop (monitor.rs) reports as it goes. The API leases the run (one at a time per org, and a
//! slot only while it is due, however many desktops try), stores what each scrape found,
//! deduplicated, keeps the Apify items in R2 and opens the proposals; the desktop runs Apify and
//! reads its items (sources.rs).
//!
//! ```text
//! POST /runs {slot, planned, plannedTiers}        → the run, or 409: under way, or not due
//! POST /runs/<run>/scrapes {leadId, source, tier} → a scrape
//! POST /scrapes/<id>/apify {apifyRunId}
//! POST /scrapes/<id>/results {costUsd, lead, lookedUp, activities}  or  /fail {error, costUsd}
//! POST /runs/<run>/lease  (every minute)          → the run, or 409: it ended, so stop
//! POST /runs/<run>/finish                         → the run, its status from its scrapes
//! ```

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::models::activities::{Engagement, Found, Kind, Target};
use crate::models::researches::Research;
use crate::models::runs::Run;
use crate::models::scrapes::{Scrape, Source};
use crate::priority::{Tier, Tiers};
use crate::remote::{Remote, query};
use crate::state::Error;

/// The most activities one report of a scrape holds (api/src/collection.rs, `MAX_ACTIVITIES`).
pub const MAX_ACTIVITIES: usize = 100;

/// One page of the org's runs, the latest first.
#[derive(Debug, Deserialize)]
pub struct RunPage {
    pub runs: Vec<Run>,
    pub next: Option<String>,
}

/// One page of a run's scrapes, in the order they started.
#[derive(Debug, Deserialize)]
pub struct ScrapePage {
    pub scrapes: Vec<Scrape>,
    pub next: Option<String>,
}

/// What a scrape found, as the API takes it: what its items showed of the lead, and each
/// activity read from its item, the item with it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    /// What it cost on Apify, in US dollars.
    pub cost_usd: f64,
    pub lead: Seen,
    /// Whether this was the lead's first check, which looks its latest post up.
    pub looked_up: bool,
    pub activities: Vec<Reported>,
}

/// What a scrape's items showed of their lead.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
}

/// An activity as the API takes it: what `sources::read` read of an item, and the item.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reported {
    kind: Kind,
    external_id: String,
    url: String,
    text: Option<String>,
    occurred_at: Option<i64>,
    target: Option<Target>,
    engagement: Option<Engagement>,
    raw: Value,
}

impl From<Found> for Reported {
    /// `found`, its item read back from the text it was kept as (a string, should it not read).
    fn from(found: Found) -> Self {
        let raw = serde_json::from_str(&found.raw).unwrap_or(Value::String(found.raw));
        Self {
            kind: found.kind,
            external_id: found.external_id,
            url: found.url,
            text: found.text,
            occurred_at: found.occurred_at,
            target: found.target,
            engagement: found.engagement,
            raw,
        }
    }
}

impl Remote {
    /// Starts a run on this desktop: `slot`'s for a scheduled one ("2026-10-22T08:00"), or now
    /// for `None`, setting out to check `planned` leads, by tier. The API's word for why not when
    /// another run of the org is under way, or the slot isn't due (it succeeded, was tried three
    /// times, or was tried within the last 15 minutes).
    pub async fn start_run(
        &self,
        slot: Option<&str>,
        planned: &Tiers,
    ) -> Result<Result<Run, String>, Error> {
        let body = json!({ "slot": slot, "planned": planned.total(), "plannedTiers": planned });
        self.attempt("/runs", body).await
    }

    /// Ends the run `id`: any of its scrapes still under way fail, and its status follows from
    /// them (all succeeded, none, or some). The API's word for why not when it ended already (its
    /// lease ran out first); an `Error` when the API could not be reached, worth trying again.
    pub async fn finish_run(&self, id: &str) -> Result<Result<Run, String>, Error> {
        self.attempt(&format!("/runs/{}/finish", segment(id)), json!({}))
            .await
    }

    /// Holds the run `id` another lease (5 minutes): this desktop is still at it, between the
    /// scrapes it reports. The API's word for why not when it ended (its lease ran out while the
    /// computer slept), which stops the run.
    pub async fn hold_run(&self, id: &str) -> Result<Result<Run, String>, Error> {
        self.attempt(&format!("/runs/{}/lease", segment(id)), json!({}))
            .await
    }

    /// A page of the org's runs, the latest first: up to `limit` (1 to 100), from the run `from`.
    pub async fn runs(&self, from: Option<&str>, limit: u32) -> Result<RunPage, Error> {
        let path = query(
            "/runs",
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// One of the org's runs; `None` for an id it has none of.
    pub async fn run(&self, id: &str) -> Result<Option<Run>, Error> {
        self.maybe(&format!("/runs/{}", segment(id))).await
    }

    /// A page of the run `id`'s scrapes, in the order they started.
    pub async fn scrapes(
        &self,
        id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<ScrapePage, Error> {
        let path = query(
            &format!("/runs/{}/scrapes", segment(id)),
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// Every scrape of the run `id`, page after page, for its report.
    pub async fn all_scrapes(&self, id: &str) -> Result<Vec<Scrape>, Error> {
        let mut scrapes = Vec::new();
        let mut from = None;
        loop {
            let page = self.scrapes(id, from.as_deref(), 100).await?;
            scrapes.extend(page.scrapes);
            match page.next {
                Some(next) => from = Some(next),
                None => return Ok(scrapes),
            }
        }
    }

    /// Starts a scrape of `lead`'s `source` in the run `run`, the lead being of `tier`. The API's
    /// word for why not when the run ended (its lease ran out), which stops the run.
    pub async fn start_scrape(
        &self,
        run: &str,
        lead: &str,
        source: Source,
        tier: Tier,
    ) -> Result<Result<Scrape, String>, Error> {
        let body = json!({ "leadId": lead, "source": source, "tier": tier });
        self.attempt(&format!("/runs/{}/scrapes", segment(run)), body)
            .await
    }

    /// Says which Apify run the scrape `id` became, to look it up in the Apify console.
    pub async fn scrape_on_apify(&self, id: &str, apify_run_id: &str) -> Result<(), Error> {
        let path = format!("/scrapes/{}/apify", segment(id));
        self.done(Method::POST, &path, json!({ "apifyRunId": apify_run_id }))
            .await
    }

    /// Fails the scrape `id`, saying why.
    pub async fn fail_scrape(&self, id: &str, error: &str) -> Result<Scrape, Error> {
        let path = format!("/scrapes/{}/fail", segment(id));
        self.post(&path, json!({ "error": error })).await
    }

    /// Records a research this desktop ran (research.rs), for the usage chart: what it asked for
    /// and what Apify charged. What it fetched goes to the agent alone.
    pub async fn record_research(&self, research: &Research) -> Result<(), Error> {
        let body = json!({
            "profileUrl": research.profile_url,
            "details": research.details,
            "posts": research.posts,
            "comments": research.comments,
            "returned": research.returned,
            "costUsd": research.cost_usd,
        });
        let _: Value = self.post("/researches", body).await?;
        Ok(())
    }

    /// Reports what the scrape `id` found: it succeeds, its new activities stored.
    pub async fn scrape_results(&self, id: &str, results: &Results) -> Result<Scrape, Error> {
        let path = format!("/scrapes/{}/results", segment(id));
        let body = serde_json::to_value(results)
            .map_err(|error| Error(format!("the results can't be sent ({error})")))?;
        self.post(&path, body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::runs::Status;
    use crate::models::scrapes::Status as ScrapeStatus;
    use crate::remote::tests::Test;
    use crate::state::tests::comment_item;

    // A run's whole life as a desktop reports it: claimed, a lead's comments scraped and
    // reported, finished; the same report again changes nothing, and a second run while one is
    // under way, or the same slot again, is refused in the API's words.
    #[tokio::test]
    async fn reports_a_run_from_its_claim_to_its_end() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let remote = jane.remote().unwrap();
        let added = remote
            .add_leads("linkedin.com/in/jane-doe", &[])
            .await
            .unwrap();
        let lead = added.leads.first().unwrap();
        let tiers = Tiers {
            fresh: 1,
            ..Tiers::default()
        };

        let run = remote
            .start_run(Some("2026-10-22T08:00"), &tiers)
            .await
            .unwrap()
            .unwrap();
        let busy = remote.start_run(None, &tiers).await.unwrap();
        let scrape = remote
            .start_scrape(&run.id, &lead.id, Source::Comments, Tier::Fresh)
            .await
            .unwrap()
            .unwrap();
        remote
            .scrape_on_apify(&scrape.id, "apify-run-1")
            .await
            .unwrap();
        let found = crate::monitor::results(crate::monitor::Returned {
            source: Source::Comments,
            lead,
            items: &[comment_item("a"), comment_item("b")],
            since: 0,
            cost_usd: 0.004,
            looked_up: false,
        });
        let reported = remote.scrape_results(&scrape.id, &found).await.unwrap();
        let held = remote.hold_run(&run.id).await.unwrap();
        let finished = remote.finish_run(&run.id).await.unwrap().unwrap();
        let late = remote.hold_run(&run.id).await.unwrap();
        let again = remote
            .start_run(Some("2026-10-22T08:00"), &tiers)
            .await
            .unwrap();

        assert_eq!(run.planned, Some(1));
        assert!(busy.is_err(), "one run at a time");
        assert_eq!(
            (reported.status, reported.found, reported.added),
            (ScrapeStatus::Succeeded, Some(2), Some(2))
        );
        assert_eq!(reported.apify_run_id.as_deref(), Some("apify-run-1"));
        assert!(held.is_ok(), "held while under way");
        assert_eq!(finished.status, Status::Succeeded);
        assert!(late.is_err(), "refused once ended, which stops a run");
        assert!(again.is_err(), "the slot ran");
        let listed = remote.all_scrapes(&run.id).await.unwrap();
        assert_eq!(listed, [reported]);
    }
}
