//! How far the run budget goes: run by run, how much of each tier (src/priority.rs: fresh,
//! active, quiet, dormant) a run checked before its budget ran out; and what a run budget would
//! check each tier in full, so the user can raise or lower theirs knowingly.
//!
//! - **A run's coverage**, per tier: the leads of that tier it checked (their posts asked for)
//!   against those it planned, as its report counts them (src/report.rs, `coverage`). A run
//!   from before runs recorded tiers is left out: it planned nothing by tier.
//! - **What a tier costs a run**: its leads, from the latest run's plan, times what a check in
//!   that tier cost lately (all its scrapes, posts and comments, over its checks of posts). A
//!   tier no check has a cost for yet costs what the tiers that have one cost on average, else
//!   what a check with nothing new costs (`sources::POSTS_PRICE.most(0)`). Each tier
//!   adds to those before it, as a run checks them in this order: covering active leads means
//!   covering the fresh ones first.
//! - **How much of a tier the run budget covers**: what the budget has left once the tiers before
//!   it are paid for buys as many checks of it as it can, rounded down, so it never claims a lead
//!   the budget cannot pay for ([`afforded`]); and those leads' share of the tier, a whole
//!   percent, also rounded down ([`percent`]).
//!
//! For example, 12 fresh leads at $0.002 a check, 160 active at $0.0019, 200 quiet at $0.00125
//! and 900 dormant at $0.00105, against a run budget of $1.00:
//!
//! | tier    | leads | a check   | a run     | adding up to | left for it | covers         |
//! | ------- | ----- | --------- | --------- | ------------ | ----------- | -------------- |
//! | fresh   | 12    | $0.00200  | $0.024    | $0.024       | $1.000      | 12, 100%       |
//! | active  | 160   | $0.00190  | $0.304    | $0.328       | $0.976      | 160, 100%      |
//! | quiet   | 200   | $0.00125  | $0.250    | $0.578       | $0.672      | 200, 100%      |
//! | dormant | 900   | $0.00105  | $0.945    | $1.523       | $0.422      | 401, 44%       |
//!
//! The dormant line: $1.00 less the $0.578 the three tiers before it cost leaves $0.422, which
//! buys 401 checks at $0.00105 (401.9, rounded down): 401 of 900 is 44.6%, so 44%.
//!
//! Pure: the runs, their checks counted by tier and source (as the API counts them, [`Checks`]),
//! and the budget come in as values, so each count is a test.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::runs::Run;
use crate::models::scrapes::Source;
use crate::priority::{Tier, Tiers};
use crate::remote::stages::StageCoverage;
use crate::report::Coverage;
use crate::sources;

/// A run's checks of one tier and source, counted, as the API answers them
/// (`GET /analytics/coverage`): how many scrapes, of how many leads, how many of them Apify
/// charged for, and what it charged for them in all.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub run_id: String,
    pub tier: Tier,
    pub source: Source,
    pub scrapes: i64,
    pub leads: i64,
    pub charged: i64,
    pub cost_usd: f64,
}

/// How far the run budget goes. See the module's doc.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BudgetCoverage {
    /// What one run may spend, as set now, in US dollars.
    pub budget_usd: f64,
    /// The runs that recorded tiers, oldest first: each tier's leads planned and checked.
    pub runs: Vec<RunCoverage>,
    /// What each tier costs a run, in the order runs check them, each adding to those before,
    /// and how much of it the run budget covers; empty before any run recorded tiers.
    pub costs: Vec<TierCost>,
    /// Each stage's leads now, and how many of them the runs checked over the same days
    /// (docs/warm.md, §7), as the API counts them; empty until [`measure_coverage`]'s caller
    /// adds them.
    pub stages: Vec<StageCoverage>,
}

/// One run's coverage.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunCoverage {
    pub run_id: String,
    /// When it started, in milliseconds.
    pub started_at: i64,
    /// Each tier, in the order runs check them.
    pub tiers: Vec<Coverage>,
}

/// What checking a tier in full costs a run, and how much of it the run budget covers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TierCost {
    pub tier: Tier,
    /// Its leads, as the latest run planned them.
    pub leads: u32,
    /// What one check of a lead of it costs, in US dollars, as checks cost lately.
    pub check_usd: f64,
    /// What checking every lead of it, and of the tiers before it, costs a run.
    pub cumulative_usd: f64,
    /// How many of its leads the run budget as set now affords, once the tiers before it are
    /// paid for.
    pub covered: u32,
    /// Those leads' share of the tier, a whole percent rounded down; `None` for a tier with no
    /// leads, which has nothing to cover.
    pub covered_percent: Option<u32>,
}

/// Measures how far `budget_usd` goes, from the `runs` that recorded tiers (oldest first) and
/// their `checks`; the stages' counts left for the caller, which reads them apart.
pub fn measure_coverage(runs: &[Run], checks: &[Checks], budget_usd: f64) -> BudgetCoverage {
    let latest_plan = runs.iter().rev().find_map(|run| run.planned_tiers);
    BudgetCoverage {
        budget_usd,
        runs: runs
            .iter()
            .filter(|run| run.planned_tiers.is_some())
            .map(|run| covered_run(run, checks))
            .collect(),
        costs: latest_plan.map_or_else(Vec::new, |plan| costs(plan, checks, budget_usd)),
        stages: Vec::new(),
    }
}

/// One run's coverage, from its own checks of posts among `checks`.
///
/// For a run planning `{ active: 3, quiet: 5 }` with posts checks of active leads a and b and
/// quiet lead c, and comments checks besides: active 2 of 3, quiet 1 of 5.
fn covered_run(run: &Run, checks: &[Checks]) -> RunCoverage {
    let planned = run.planned_tiers.unwrap_or_default();
    let checked = |tier: Tier| -> i64 {
        checks
            .iter()
            .filter(|checks| {
                checks.run_id == run.id && checks.source == Source::Posts && checks.tier == tier
            })
            .map(|checks| checks.leads)
            .sum()
    };
    RunCoverage {
        run_id: run.id.clone(),
        started_at: run.started_at,
        tiers: Tier::ALL
            .into_iter()
            .map(|tier| Coverage {
                tier,
                planned: planned.of(tier),
                checked: u32::try_from(checked(tier)).unwrap_or(0),
            })
            .collect(),
    }
}

/// What each tier of `plan` costs a run, adding up in the order runs check them, with how much
/// of it `budget_usd` covers. See the module's doc for the example.
fn costs(plan: Tiers, checks: &[Checks], budget_usd: f64) -> Vec<TierCost> {
    let measured: BTreeMap<Tier, f64> = Tier::ALL
        .into_iter()
        .filter_map(|tier| Some((tier, check_usd(checks, tier)?)))
        .collect();
    let fallback = average(measured.values().copied()).unwrap_or(sources::POSTS_PRICE.most(0));
    let mut cumulative_usd = 0.0;
    Tier::ALL
        .into_iter()
        .map(|tier| {
            let check_usd = measured.get(&tier).copied().unwrap_or(fallback);
            let leads = plan.of(tier);
            let left_usd = budget_usd - cumulative_usd;
            cumulative_usd += f64::from(leads) * check_usd;
            let covered = afforded(leads, check_usd, left_usd);
            TierCost {
                tier,
                leads,
                check_usd,
                cumulative_usd,
                covered,
                covered_percent: percent(covered, leads),
            }
        })
        .collect()
}

/// How many of a tier's `leads` checks at `check_usd` each the `left_usd` of the budget pays
/// for: as many as fit, rounded down, never more than the tier has, none when nothing is left.
///
/// | leads | a check   | left    | afforded                                     |
/// | ----- | --------- | ------- | -------------------------------------------- |
/// | 900   | $0.00105  | $0.422  | 401 (401.9 rounded down)                     |
/// | 200   | $0.00125  | $0.672  | 200 (537 fit; the tier has 200)              |
/// | 900   | $0.00105  | $0.000  | 0                                            |
/// | 900   | $0.00105  | −$0.10  | 0 (the tiers before it already overspent)    |
/// | 10    | $0.00100  | $0.010  | 10 (exact: floating-point dust is let pass)  |
/// | 10    | $0        | any     | 10 (a free check: every lead)                |
fn afforded(leads: u32, check_usd: f64, left_usd: f64) -> u32 {
    if check_usd <= 0.0 {
        return leads;
    }
    if left_usd <= 0.0 {
        return 0;
    }
    // A hair of tolerance, so $0.010 / $0.001 is 10 and not 9.999…
    let fits = ((left_usd + 1e-9) / check_usd).floor();
    if fits >= f64::from(leads) {
        return leads;
    }
    // Below `leads`, a u32, and not negative: the conversion keeps it whole.
    u32::try_from(fits as u64).unwrap_or(leads)
}

/// `covered` of `leads` as a whole percent, rounded down so it never says more than is covered;
/// `None` for no leads.
///
/// | covered | leads | percent |
/// | ------- | ----- | ------- |
/// | 401     | 900   | 44      |
/// | 899     | 900   | 99      |
/// | 900     | 900   | 100     |
/// | 0       | 900   | 0       |
/// | 0       | 0     | none    |
fn percent(covered: u32, leads: u32) -> Option<u32> {
    if leads == 0 {
        return None;
    }
    let hundredths = u64::from(covered) * 100 / u64::from(leads);
    Some(u32::try_from(hundredths).unwrap_or(100))
}

/// What a check of a lead in `tier` cost: what its scrapes (posts and comments) were charged,
/// over its checks of posts; `None` before any check of the tier has a cost.
///
/// For posts checks of $0.001 and $0.002 and a comments check of $0.003, all active: $0.006 over
/// 2 checks, $0.003 a check.
fn check_usd(checks: &[Checks], tier: Tier) -> Option<f64> {
    let of_tier: Vec<&Checks> = checks.iter().filter(|checks| checks.tier == tier).collect();
    let priced: i64 = of_tier
        .iter()
        .filter(|checks| checks.source == Source::Posts)
        .map(|checks| checks.charged)
        .sum();
    if priced == 0 {
        return None;
    }
    let charged: f64 = of_tier.iter().map(|checks| checks.cost_usd).sum();
    Some(charged / priced as f64)
}

// The mean of some values; `None` for none.
fn average(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0_u32), |(sum, n), value| (sum + value, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::runs::{Status as RunStatus, Trigger};
    use crate::models::scrapes::{Scrape, Status};

    // A run started at `at`, its id "run-<at>", planning `plan`.
    fn run(at: i64, plan: Tiers) -> Run {
        Run {
            id: format!("run-{at}"),
            trigger: Trigger::Scheduled,
            slot: None,
            status: RunStatus::Succeeded,
            planned: Some(i64::from(plan.total())),
            planned_tiers: Some(plan),
            started_at: at,
            heard_at: Some(at),
            finished_at: Some(at + 1),
        }
    }

    // A check of `lead`'s `source` by the run started at `at`, in `tier`, charged `cost`.
    fn check(at: i64, lead: &str, source: Source, tier: Tier, cost: f64) -> Scrape {
        Scrape {
            id: format!("{lead}-{at}-{}", source.as_str()),
            run_id: format!("run-{at}"),
            lead_id: lead.to_string(),
            source,
            status: Status::Succeeded,
            apify_run_id: None,
            found: Some(0),
            added: Some(0),
            error: None,
            cost_usd: Some(cost),
            tier: Some(tier),
            started_at: at,
            finished_at: Some(at + 1),
        }
    }

    // `scrapes` counted by run, tier and source, as the API counts them (its `checks_since`).
    fn counted(scrapes: &[Scrape]) -> Vec<Checks> {
        let mut checks: Vec<Checks> = Vec::new();
        for scrape in scrapes {
            let tier = scrape.tier.expect("a tiered check");
            let same = |checks: &&mut Checks| {
                checks.run_id == scrape.run_id
                    && checks.tier == tier
                    && checks.source == scrape.source
            };
            let others_of_lead = scrapes.iter().any(|other| {
                other.id != scrape.id
                    && other.run_id == scrape.run_id
                    && other.tier == scrape.tier
                    && other.source == scrape.source
                    && other.lead_id == scrape.lead_id
                    && other.id < scrape.id
            });
            match checks.iter_mut().find(same) {
                Some(found) => {
                    found.scrapes += 1;
                    found.leads += i64::from(!others_of_lead);
                    found.charged += i64::from(scrape.cost_usd.is_some());
                    found.cost_usd += scrape.cost_usd.unwrap_or(0.0);
                }
                None => checks.push(Checks {
                    run_id: scrape.run_id.clone(),
                    tier,
                    source: scrape.source,
                    scrapes: 1,
                    leads: 1,
                    charged: i64::from(scrape.cost_usd.is_some()),
                    cost_usd: scrape.cost_usd.unwrap_or(0.0),
                }),
            }
        }
        checks
    }

    fn plan(fresh: u32, active: u32, quiet: u32, dormant: u32) -> Tiers {
        Tiers {
            fresh,
            active,
            quiet,
            dormant,
        }
    }

    // Each tier of a run, as (tier, planned, checked).
    type Shares = Vec<(Tier, u32, u32)>;

    fn shares(run: &RunCoverage) -> Shares {
        run.tiers
            .iter()
            .map(|share| (share.tier, share.planned, share.checked))
            .collect()
    }

    #[test]
    fn counts_each_runs_tiers_from_its_own_checks() {
        let morning = 8;
        let afternoon = 13;
        let runs = [
            run(morning, plan(0, 3, 5, 0)),
            run(afternoon, plan(0, 4, 5, 0)),
        ];
        let scrapes = [
            check(morning, "a", Source::Posts, Tier::Active, 0.001),
            check(morning, "b", Source::Posts, Tier::Active, 0.001),
            // A comments check is not another lead.
            check(morning, "a", Source::Comments, Tier::Active, 0.001),
            check(afternoon, "a", Source::Posts, Tier::Active, 0.001),
            check(afternoon, "c", Source::Posts, Tier::Quiet, 0.001),
        ];

        let covered = measure_coverage(&runs, &counted(&scrapes), 1.0);

        let by_run: Vec<(i64, Shares)> = covered
            .runs
            .iter()
            .map(|run| (run.started_at, shares(run)))
            .collect();
        assert_eq!(
            by_run,
            [
                (
                    morning,
                    vec![
                        (Tier::Fresh, 0, 0),
                        (Tier::Active, 3, 2),
                        (Tier::Quiet, 5, 0),
                        (Tier::Dormant, 0, 0),
                    ]
                ),
                (
                    afternoon,
                    vec![
                        (Tier::Fresh, 0, 0),
                        (Tier::Active, 4, 1),
                        (Tier::Quiet, 5, 1),
                        (Tier::Dormant, 0, 0),
                    ]
                ),
            ]
        );
    }

    #[test]
    fn leaves_out_the_runs_from_before_tiers() {
        let before = Run {
            planned: None,
            planned_tiers: None,
            ..run(1, plan(0, 0, 0, 0))
        };

        let covered = measure_coverage(&[before, run(2, plan(1, 0, 0, 0))], &[], 1.0);

        let started: Vec<i64> = covered.runs.iter().map(|run| run.started_at).collect();
        assert_eq!(started, [2]);
    }

    #[test]
    fn affords_as_many_checks_as_the_budget_left_buys() {
        // The table on `afforded`.
        assert_eq!(afforded(900, 0.00105, 0.422), 401);
        assert_eq!(afforded(200, 0.00125, 0.672), 200);
        assert_eq!(afforded(900, 0.00105, 0.0), 0);
        assert_eq!(afforded(900, 0.00105, -0.10), 0);
        assert_eq!(afforded(10, 0.001, 0.010), 10);
        assert_eq!(afforded(10, 0.0, 0.0), 10);
    }

    #[test]
    fn says_the_share_covered_rounded_down() {
        // The table on `percent`.
        assert_eq!(percent(401, 900), Some(44));
        assert_eq!(percent(899, 900), Some(99));
        assert_eq!(percent(900, 900), Some(100));
        assert_eq!(percent(0, 900), Some(0));
        assert_eq!(percent(0, 0), None);
    }

    #[test]
    fn adds_up_what_each_tier_costs_and_how_much_of_it_the_budget_covers() {
        // The module's example: fresh $0.002 a check, active $0.0019, quiet $0.00125, dormant
        // $0.00105, against $1.00.
        let runs = [run(0, plan(12, 160, 200, 900))];
        let scrapes = [
            check(0, "f", Source::Posts, Tier::Fresh, 0.002),
            check(0, "a", Source::Posts, Tier::Active, 0.0019),
            check(0, "q", Source::Posts, Tier::Quiet, 0.00125),
            check(0, "d", Source::Posts, Tier::Dormant, 0.00105),
        ];

        let costs = measure_coverage(&runs, &counted(&scrapes), 1.0).costs;

        let rows: Vec<(Tier, u32, u32, Option<u32>)> = costs
            .iter()
            .map(|cost| (cost.tier, cost.leads, cost.covered, cost.covered_percent))
            .collect();
        assert_eq!(
            rows,
            [
                (Tier::Fresh, 12, 12, Some(100)),
                (Tier::Active, 160, 160, Some(100)),
                (Tier::Quiet, 200, 200, Some(100)),
                // $1.00 − $0.578 = $0.422 buys 401 checks at $0.00105: 44% of 900.
                (Tier::Dormant, 900, 401, Some(44)),
            ]
        );
        let cumulative: Vec<f64> = costs.iter().map(|cost| cost.cumulative_usd).collect();
        for (got, expected) in cumulative.iter().zip([0.024, 0.328, 0.578, 1.523]) {
            assert!((got - expected).abs() < 1e-9, "{got} ≠ {expected}");
        }
    }

    #[test]
    fn counts_a_leads_comments_in_what_its_check_costs() {
        let scrapes = [
            check(0, "a", Source::Posts, Tier::Active, 0.001),
            check(0, "b", Source::Posts, Tier::Active, 0.002),
            check(0, "a", Source::Comments, Tier::Active, 0.003),
        ];

        let usd = check_usd(&counted(&scrapes), Tier::Active).unwrap();

        assert!((usd - 0.003).abs() < 1e-9);
        assert_eq!(check_usd(&counted(&scrapes), Tier::Quiet), None);
    }

    #[test]
    fn costs_an_unmeasured_tier_as_the_others_on_average_else_as_a_quiet_check() {
        let runs = [run(0, plan(0, 1, 1, 0))];
        let scrapes = [check(0, "a", Source::Posts, Tier::Active, 0.003)];

        let costs = measure_coverage(&runs, &counted(&scrapes), 1.0).costs;
        let quiet = costs.iter().find(|cost| cost.tier == Tier::Quiet).unwrap();
        assert!((quiet.check_usd - 0.003).abs() < 1e-9);

        let unmeasured = measure_coverage(&runs, &[], 1.0).costs;
        let active = unmeasured
            .iter()
            .find(|cost| cost.tier == Tier::Active)
            .unwrap();
        assert!((active.check_usd - 0.00105).abs() < 1e-9);
    }

    #[test]
    fn has_no_costs_before_any_run_recorded_tiers() {
        let covered = measure_coverage(&[], &[], 2.0);

        assert!(covered.runs.is_empty());
        assert!(covered.costs.is_empty());
        assert!((covered.budget_usd - 2.0).abs() < 1e-9);
    }
}
