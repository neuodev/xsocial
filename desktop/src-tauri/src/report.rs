//! A run's report, in a few numbers rather than one row per check: how many leads it set out to
//! check and how many it reached before its budget ran out, both by tier
//! (src/priority.rs); what it found, what was new and what it cost; which leads had something
//! new; and how many checks failed.
//!
//! For example, a run planning 12 fresh, 160 active, 200 quiet and 900 dormant leads, which
//! reached 12, 160 and 80 before the budget ran out:
//!
//! ```text
//! planned 1,272 · checked 252 · not reached 1,020
//! fresh 12/12 · active 160/160 · quiet 80/200 · dormant 0/900
//! ```
//!
//! A lead counts as checked once its posts were asked for, whether that succeeded or failed: it
//! was reached. Pure: the run and its scrapes come in as values, so each count is a test.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;

use crate::models::runs::Run;
use crate::models::scrapes::{Scrape, Source, Status};
use crate::priority::Tier;

/// A run, summed up. See the module's doc.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The leads it set out to check; `None` for the runs before runs recorded it.
    pub planned: Option<u32>,
    /// The leads it reached: those whose posts it asked for.
    pub checked: u32,
    /// The leads planned but not reached, as the run's budget ran out first; `None` when
    /// `planned` is.
    pub not_reached: Option<u32>,
    /// The leads with at least one check that failed.
    pub failed: u32,
    /// Activities found, and how many of those were new, across its checks.
    pub found: i64,
    pub added: i64,
    /// What Apify charged for its checks, in US dollars, as far as it said.
    pub cost_usd: f64,
    /// Each tier, in the order the run checks them: how many it planned and how many it
    /// reached. Empty for the runs before runs recorded tiers.
    pub tiers: Vec<Coverage>,
    /// The leads with something new, the most first.
    pub news: Vec<News>,
}

/// How much of one tier a run reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub tier: Tier,
    pub planned: u32,
    pub checked: u32,
}

/// A lead a run found something new for, and how many.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct News {
    pub lead_id: String,
    pub added: i64,
}

/// The report of `run` from its `scrapes`.
pub fn report(run: &Run, scrapes: &[Scrape]) -> Report {
    let posts: Vec<&Scrape> = scrapes
        .iter()
        .filter(|scrape| scrape.source == Source::Posts)
        .collect();
    let checked = count(leads(&posts));
    let planned = run
        .planned
        .map(|planned| u32::try_from(planned).unwrap_or(0));
    let failed: Vec<&Scrape> = scrapes
        .iter()
        .filter(|scrape| scrape.status == Status::Failed)
        .collect();
    Report {
        planned,
        checked,
        not_reached: planned.map(|planned| planned.saturating_sub(checked)),
        failed: count(leads(&failed)),
        found: scrapes.iter().filter_map(|scrape| scrape.found).sum(),
        added: scrapes.iter().filter_map(|scrape| scrape.added).sum(),
        cost_usd: scrapes.iter().filter_map(|scrape| scrape.cost_usd).sum(),
        tiers: coverage(run, &posts),
        news: news(scrapes),
    }
}

/// Each tier's planned leads against those reached, from the run's checks of posts (`posts`);
/// none when the run did not record tiers. Also what the budget's coverage across runs counts
/// (src/coverage.rs).
///
/// For a plan of `{ fresh: 2, active: 3, quiet: 0, dormant: 5 }` and posts checks of both fresh
/// leads and one active one: `[fresh 2/2, active 1/3, quiet 0/0, dormant 0/5]`.
pub fn coverage(run: &Run, posts: &[&Scrape]) -> Vec<Coverage> {
    let Some(planned) = run.planned_tiers else {
        return Vec::new();
    };
    Tier::ALL
        .into_iter()
        .map(|tier| {
            let of_tier: Vec<&Scrape> = posts
                .iter()
                .copied()
                .filter(|scrape| scrape.tier == Some(tier))
                .collect();
            Coverage {
                tier,
                planned: planned.of(tier),
                checked: count(leads(&of_tier)),
            }
        })
        .collect()
}

/// The leads with something new, what each added across its checks, the most first, then by
/// lead for a stable order. A lead with nothing new is left out.
///
/// For checks adding jane 1 (posts) and 2 (comments), john 0 and omar 1:
/// `[jane 3, omar 1]`.
fn news(scrapes: &[Scrape]) -> Vec<News> {
    let added = scrapes
        .iter()
        .fold(BTreeMap::<&str, i64>::new(), |mut added, scrape| {
            *added.entry(scrape.lead_id.as_str()).or_default() += scrape.added.unwrap_or(0);
            added
        });
    let mut news: Vec<News> = added
        .into_iter()
        .filter(|(_, added)| *added > 0)
        .map(|(lead_id, added)| News {
            lead_id: lead_id.to_string(),
            added,
        })
        .collect();
    news.sort_by(|a, b| {
        b.added
            .cmp(&a.added)
            .then_with(|| a.lead_id.cmp(&b.lead_id))
    });
    news
}

// The distinct leads among some scrapes: a lead with two checks counts once.
fn leads<'a>(scrapes: &[&'a Scrape]) -> BTreeSet<&'a str> {
    scrapes
        .iter()
        .map(|scrape| scrape.lead_id.as_str())
        .collect()
}

// A number of leads as the report carries it.
fn count(leads: BTreeSet<&str>) -> u32 {
    u32::try_from(leads.len()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::runs::{Status as RunStatus, Trigger};
    use crate::priority::Tiers;

    fn run(planned: Option<Tiers>) -> Run {
        Run {
            id: "run".to_string(),
            trigger: Trigger::Manual,
            slot: None,
            status: RunStatus::Succeeded,
            planned: planned.map(|tiers| i64::from(tiers.total())),
            planned_tiers: planned,
            started_at: 0,
            heard_at: Some(0),
            finished_at: Some(1),
        }
    }

    // A check of `lead`'s `source`, in `tier`, that found `found` and added `added`, charged
    // `cost`.
    fn check(lead: &str, source: Source, tier: Tier, added: i64, cost: f64) -> Scrape {
        Scrape {
            id: format!("{lead}-{}", source.as_str()),
            run_id: "run".to_string(),
            lead_id: lead.to_string(),
            source,
            status: Status::Succeeded,
            apify_run_id: None,
            found: Some(added),
            added: Some(added),
            error: None,
            cost_usd: Some(cost),
            tier: Some(tier),
            started_at: 0,
            finished_at: Some(1),
        }
    }

    #[test]
    fn says_how_far_the_budget_went_by_tier() {
        let planned = Tiers {
            fresh: 2,
            active: 3,
            quiet: 0,
            dormant: 5,
        };
        let failed = Scrape {
            status: Status::Failed,
            found: None,
            added: None,
            error: Some("402".to_string()),
            cost_usd: None,
            ..check("omar", Source::Posts, Tier::Active, 0, 0.0)
        };
        let scrapes = [
            check("nour", Source::Posts, Tier::Fresh, 1, 0.002),
            check("sara", Source::Posts, Tier::Fresh, 0, 0.001),
            check("jane", Source::Posts, Tier::Active, 1, 0.002),
            // Her comments are a second check of the same lead: she counts once.
            check("jane", Source::Comments, Tier::Active, 2, 0.004),
            failed,
        ];

        let report = report(&run(Some(planned)), &scrapes);

        assert_eq!(
            (
                report.planned,
                report.checked,
                report.not_reached,
                report.failed
            ),
            (Some(10), 4, Some(6), 1)
        );
        assert_eq!((report.found, report.added), (4, 4));
        assert!((report.cost_usd - 0.009).abs() < 1e-9);
        let tiers: Vec<(Tier, u32, u32)> = report
            .tiers
            .iter()
            .map(|tier| (tier.tier, tier.planned, tier.checked))
            .collect();
        assert_eq!(
            tiers,
            [
                (Tier::Fresh, 2, 2),
                (Tier::Active, 3, 2),
                (Tier::Quiet, 0, 0),
                (Tier::Dormant, 5, 0),
            ]
        );
        let news: Vec<(&str, i64)> = report
            .news
            .iter()
            .map(|news| (news.lead_id.as_str(), news.added))
            .collect();
        assert_eq!(news, [("jane", 3), ("nour", 1)]);
    }

    #[test]
    fn has_no_plan_or_tiers_for_the_runs_before() {
        let scrapes = [check("jane", Source::Posts, Tier::Active, 0, 0.001)];

        let report = report(&run(None), &scrapes);

        assert_eq!((report.planned, report.checked), (None, 1));
        assert_eq!(report.not_reached, None);
        assert!(report.tiers.is_empty());
        assert!(report.news.is_empty());
    }
}
