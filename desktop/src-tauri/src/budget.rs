//! What each run spent on Apify, against the run budget in US dollars, and the research the
//! agent ran, day by day, which no budget caps. Pure rules, no clock and no database, so each
//! case below is a test; `AppState::usage` (src/state.rs) feeds them what Apify charged: each
//! lead's check (models::scrapes) and, for the runs before runs checked leads one by one, each
//! run's usage (models::usage).

use std::collections::HashMap;

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Serialize;

use crate::models::researches::Research;
use crate::models::runs::Run;

/// One run on the usage chart.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunSpend {
    pub run_id: String,
    /// When it started, in milliseconds.
    pub started_at: i64,
    /// What Apify charged for its checks, in US dollars, as far as it said.
    pub spent_usd: f64,
}

/// The chart's runs, in the order given (oldest first), each with what its `charges` add up to.
/// Each charge is (its run's id, US dollars); a run with none spent nothing, and is 0, so the
/// chart has a point for every run.
///
/// For runs a, b and c, and charges a $0.002, a $0.001 and c $0.03:
/// `[{ a, 0.003 }, { b, 0.0 }, { c, 0.03 }]`. A charge of a run not given is left out.
pub fn run_spend(runs: &[Run], charges: &[(String, f64)]) -> Vec<RunSpend> {
    let by_run = charges
        .iter()
        .fold(HashMap::<&str, f64>::new(), |mut by_run, (run_id, usd)| {
            *by_run.entry(run_id.as_str()).or_default() += usd;
            by_run
        });
    runs.iter()
        .map(|run| RunSpend {
            run_id: run.id.clone(),
            started_at: run.started_at,
            spent_usd: by_run.get(run.id.as_str()).copied().unwrap_or(0.0),
        })
        .collect()
}

/// One day of the research the agent ran on profiles (src/research.rs), which no budget caps:
/// each is asked for by the user.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchDay {
    /// The local date, "2026-10-11".
    pub date: String,
    /// How many profiles were researched that day.
    pub researches: i64,
    /// Items Apify returned (and billed) for them: details, posts and comments.
    pub returned: i64,
    /// What Apify charged for them, in US dollars, as far as it said.
    pub cost_usd: f64,
}

/// The chart's days of research: for each of `days`, how many were run, what they returned and
/// what they cost. `date_of` gives a row's local date, as for [`daily_spend`].
///
/// For example, two research on Oct 11, of 12 items for $0.03 and 21 for $0.05, and one on
/// Oct 12 that returned nothing: `[{ "2026-10-11", 2, 33, 0.08 }, { "2026-10-12", 1, 0, 0.0 }]`.
pub fn research_daily(
    rows: &[Research],
    days: &[NaiveDate],
    date_of: impl Fn(i64) -> NaiveDate,
) -> Vec<ResearchDay> {
    days.iter()
        .map(|day| {
            let today: Vec<&Research> = rows
                .iter()
                .filter(|row| date_of(row.created_at) == *day)
                .collect();
            ResearchDay {
                date: day.format("%Y-%m-%d").to_string(),
                researches: i64::try_from(today.len()).unwrap_or(i64::MAX),
                returned: today.iter().map(|row| i64::from(row.returned)).sum(),
                cost_usd: today.iter().filter_map(|row| row.cost_usd).sum(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_MS: i64 = 24 * 60 * 60 * 1000;

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    // Day 0 of the epoch is October 11th, for the tests.
    fn date_of(ms: i64) -> NaiveDate {
        date(11 + u32::try_from(ms / DAY_MS).unwrap())
    }

    #[test]
    fn adds_up_what_each_run_was_charged() {
        use crate::models::runs::{Status, Trigger};

        let run = |id: &str, at: i64| Run {
            id: id.to_string(),
            trigger: Trigger::Manual,
            slot: None,
            status: Status::Succeeded,
            planned: None,
            planned_tiers: None,
            started_at: at,
            finished_at: Some(at + 1),
        };
        let charge = |run_id: &str, usd: f64| (run_id.to_string(), usd);
        let charges = [
            charge("a", 0.002),
            charge("a", 0.001),
            charge("c", 0.03),
            // A run not on the chart: left out.
            charge("z", 9.0),
        ];

        let chart = run_spend(&[run("a", 1), run("b", 2), run("c", 3)], &charges);

        let ids: Vec<&str> = chart.iter().map(|run| run.run_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        let spent: Vec<f64> = chart.iter().map(|run| run.spent_usd).collect();
        assert!((spent[0] - 0.003).abs() < 1e-9);
        assert_eq!(spent[1], 0.0);
        assert!((spent[2] - 0.03).abs() < 1e-9);
    }

    #[test]
    fn counts_each_days_research() {
        let research = |created_at: i64, returned: u32, cost_usd: Option<f64>| Research {
            profile_url: "https://www.linkedin.com/in/jane-doe".to_string(),
            details: true,
            posts: 10,
            comments: 10,
            returned,
            cost_usd,
            created_at,
        };
        let rows = [
            research(0, 12, Some(0.03)),
            research(1, 21, Some(0.05)),
            research(DAY_MS, 0, None),
        ];
        let days = [date(11), date(12)];

        let charted = research_daily(&rows, &days, date_of);

        assert_eq!(charted[0].date, "2026-10-11");
        assert_eq!((charted[0].researches, charted[0].returned), (2, 33));
        assert!((charted[0].cost_usd - 0.08).abs() < 1e-9);
        assert_eq!((charted[1].researches, charted[1].cost_usd), (1, 0.0));
    }
}
