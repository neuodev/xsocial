//! What the monitor may spend on Apify, what it spent, and what it would have spent without a
//! budget. Pure rules, no clock and no database, so each case below is a test; `AppState::usage`
//! (src/state.rs) feeds them the `usage` rows (models::usage) and the settings.
//!
//! A budget is a number of items per run and source, as HarvestAPI bills them (about $2 per
//! 1,000): a run asks each actor once for every lead, and Apify stops it at the budget. Most leads
//! do nothing on a given day and cost nothing, so a budget is shared by the leads that did.

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Serialize;

use crate::models::researches::Research;
use crate::models::usage::Usage;

/// One day of one source on the usage chart.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// The local date, "2026-10-11".
    pub date: String,
    /// Items Apify returned (and billed) that day.
    pub used: i64,
    /// Items the budget allows a day: the budget per run times the runs a day.
    pub budget: i64,
    /// Items the runs that day would have returned without a budget; `used` when none was cut
    /// short ([`demand`]).
    pub demand: i64,
    /// What Apify charged that day, in US dollars, as far as it said.
    pub cost_usd: f64,
}

/// How many items a lead returns per run on average, from the runs the budget did not cut
/// short (only those show what the leads really do); `None` before there is one.
///
/// For example, two uncapped runs over 50 leads returning 10 and 20 items: 30 / 100 = 0.3.
/// A capped run is left out: it stopped at its budget, so it shows the budget, not the leads.
pub fn rate(rows: &[Usage]) -> Option<f64> {
    let uncapped = rows.iter().filter(|row| !row.capped() && row.leads > 0);
    let (items, leads) = uncapped.fold((0, 0), |(items, leads), row| {
        (items + row.returned, leads + row.leads)
    });
    if leads == 0 {
        return None;
    }
    Some(items as f64 / leads as f64)
}

/// The items one run would have returned without a budget.
///
/// | the run                                     | demand                                     |
/// | ------------------------------------------- | ------------------------------------------ |
/// | not cut short, 12 items                     | 12: it returned all there was              |
/// | cut at 100, 1,000 leads, rate 0.3           | 300: the leads' usual rate, 0.3 × 1,000    |
/// | cut at 100, 1,000 leads, rate 0.05          | 100: never less than what it did return    |
/// | cut at 100, 1,000 leads, no rate, 40 active | 2,500: the active leads' share, 100 × 1,000 / 40 |
/// | cut at 100, no rate, none active            | 100                                        |
///
/// The last rows are the first runs, before any run under budget has shown the usual rate: the
/// leads reached so far stand for all of them, which overestimates (the most active answer
/// first) until a run under budget gives the rate.
pub fn demand(row: &Usage, rate: Option<f64>) -> i64 {
    if !row.capped() {
        return row.returned;
    }
    let estimate = match rate {
        Some(rate) => (rate * row.leads as f64).round() as i64,
        None if row.active > 0 => row.returned * row.leads / row.active,
        None => row.returned,
    };
    estimate.max(row.returned)
}

/// The chart's days for one source: for each of `days`, what its rows used, cost and demanded,
/// against `budget_per_day`. `date_of` gives a row's local date from its timestamp, so the
/// clock and the time zone stay outside.
///
/// For example, a budget of 100 a run, two runs a day: each day's budget is 200; a day with a
/// run returning 80 and one cut at 100 (rate 0.3, 1,000 leads) used 180 and demanded 380.
pub fn daily(
    rows: &[Usage],
    days: &[NaiveDate],
    budget_per_day: i64,
    date_of: impl Fn(i64) -> NaiveDate,
) -> Vec<Day> {
    let rate = rate(rows);
    days.iter()
        .map(|day| {
            let today: Vec<&Usage> = rows
                .iter()
                .filter(|row| date_of(row.created_at) == *day)
                .collect();
            Day {
                date: day.format("%Y-%m-%d").to_string(),
                used: today.iter().map(|row| row.returned).sum(),
                budget: budget_per_day,
                demand: today.iter().map(|row| demand(row, rate)).sum(),
                cost_usd: today.iter().filter_map(|row| row.cost_usd).sum(),
            }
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
/// what they cost. `date_of` gives a row's local date, as for [`daily`].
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
    use crate::models::scrapes::Source;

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
        let first = NaiveDate::from_ymd_opt(2026, 10, 11).unwrap();
        let days = [first, first.succ_opt().unwrap()];
        let date_of = |ms: i64| if ms < DAY_MS { days[0] } else { days[1] };

        let charted = research_daily(&rows, &days, date_of);

        assert_eq!(charted[0].date, "2026-10-11");
        assert_eq!((charted[0].researches, charted[0].returned), (2, 33));
        assert!((charted[0].cost_usd - 0.08).abs() < 1e-9);
        assert_eq!((charted[1].researches, charted[1].cost_usd), (1, 0.0));
    }

    const DAY_MS: i64 = 24 * 60 * 60 * 1000;

    fn row(created_at: i64, leads: i64, active: i64, returned: i64) -> Usage {
        Usage {
            run_id: "run".to_string(),
            source: Source::Posts,
            leads,
            active,
            budget: 100,
            returned,
            cost_usd: Some(returned as f64 * 0.002),
            created_at,
        }
    }

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    // Day 0 of the epoch is October 1st, for the tests.
    fn date_of(ms: i64) -> NaiveDate {
        date(1 + u32::try_from(ms / DAY_MS).unwrap())
    }

    #[test]
    fn learns_the_rate_from_runs_under_budget_only() {
        assert_eq!(rate(&[]), None);
        assert_eq!(rate(&[row(0, 50, 5, 100)]), None);
        assert_eq!(
            rate(&[row(0, 50, 5, 10), row(0, 50, 9, 20), row(0, 50, 50, 100)]),
            Some(0.3)
        );
    }

    #[test]
    fn estimates_what_a_run_cut_short_would_have_returned() {
        assert_eq!(demand(&row(0, 1_000, 8, 12), Some(0.3)), 12);
        assert_eq!(demand(&row(0, 1_000, 40, 100), Some(0.3)), 300);
        assert_eq!(demand(&row(0, 1_000, 40, 100), Some(0.05)), 100);
        assert_eq!(demand(&row(0, 1_000, 40, 100), None), 2_500);
        assert_eq!(demand(&row(0, 1_000, 0, 100), None), 100);
    }

    #[test]
    fn adds_up_each_day() {
        let rows = [
            row(0, 1_000, 30, 80),
            row(DAY_MS / 2, 1_000, 40, 100),
            row(2 * DAY_MS, 1_000, 5, 6),
        ];
        let days = [date(1), date(2), date(3)];

        let chart = daily(&rows, &days, 200, date_of);

        // The rate is learnt from the two runs under budget: (80 + 6) / 2,000 = 0.043, so the
        // capped run's demand is 43, less than it returned, and stays at 100.
        assert_eq!(chart.len(), 3);
        let [first, second, third] = chart.try_into().unwrap();
        assert_eq!(first.date, "2026-10-01");
        assert_eq!((first.used, first.budget, first.demand), (180, 200, 180));
        assert!((first.cost_usd - 0.36).abs() < 1e-9);
        assert_eq!((second.used, second.demand, second.cost_usd), (0, 0, 0.0));
        assert_eq!((third.used, third.demand), (6, 6));
    }
}
