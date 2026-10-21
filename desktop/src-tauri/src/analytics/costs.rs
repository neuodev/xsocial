//! What checking the leads costs on Apify, against what it brings, day by day, week by week and
//! month by month: what was spent, on how many leads, how many of them were active and how many
//! responded to the user, what each active and each responding lead cost, and what went on the
//! leads that stayed silent.
//!
//! A period is local: a day; a week, Sunday to Saturday, as the list's growth counts them
//! (leads.rs); or a calendar month. Each period counts on its own:
//!
//! - **spent**: what the checks started in it cost (`Scrapes::lead_charges_since`: a check's own
//!   charge, or its share of a run that asked about every lead at once);
//! - **checked**: the leads with at least one such check;
//! - **active**: the leads that posted or commented in it, whether or not a check in it found it
//!   (a post on Monday evening is found by Tuesday's check, so a day can count a lead active
//!   that the next day paid to find);
//! - **responded**: the leads that liked or replied to a comment of the user's in it;
//! - **silent**: what the checks of the leads checked in it but not active in it cost: what
//!   watching the leads that did nothing cost.
//!
//! The periods run from the one Apify first priced a check in (none before: a period with no
//! known cost would read as free) to the current one, so far, at most the last [`DAYS`],
//! [`WEEKS`] or [`MONTHS`].
//!
//! Every lead counts, removed ones too: they were checked, and cost, while on the list.
//!
//! Pure: the charges, the posts, the responses, today and the time zone come in as values, so
//! each number is a test.

use std::collections::HashSet;
use std::iter;

use chrono::{Datelike, Days, Months, NaiveDate, TimeZone};
use schemars::JsonSchema;
use serde::Serialize;

use super::leads::{local_date, week_start};
use crate::models::scrapes::Charge;

/// How many days, weeks and months the costs show at most, the latest ones.
pub const DAYS: u32 = 30;
pub const WEEKS: u32 = 12;
pub const MONTHS: u32 = 12;

/// The costs by day, by week and by month, each oldest first, the current period, so far, last.
/// All empty before Apify priced a check.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Costs {
    pub days: Vec<Period>,
    pub weeks: Vec<Period>,
    pub months: Vec<Period>,
}

/// One period's costs. See the module's doc for what each number counts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    /// Its first local day: "2026-10-21" for a day, its Sunday for a week, the 1st for a month.
    pub start: String,
    /// In US dollars.
    pub spent_usd: f64,
    pub checked: u32,
    pub active: u32,
    pub responded: u32,
    /// `spent_usd` over `active`; `None` without active leads.
    pub per_active_usd: Option<f64>,
    /// `spent_usd` over `responded`; `None` without responding leads.
    pub per_responded_usd: Option<f64>,
    /// In US dollars, part of `spent_usd`.
    pub silent_usd: f64,
}

/// What the costs are counted from: every check's charge, and (the lead's id, when) of each post
/// or comment and of each response of a lead's own to a comment of the user's.
pub struct Facts<'a> {
    pub charges: &'a [Charge],
    pub posted: &'a [(String, i64)],
    pub responded: &'a [(String, i64)],
}

/// The costs as of `today` in `zone`.
///
/// For example, on Wednesday Oct 21 with Jane checked for $0.002 and Omar for $0.001 that day,
/// Jane having posted and replied to the user's comment, today's period is
/// `{ start: "2026-10-21", spent_usd: 0.003, checked: 2, active: 1, responded: 1,
/// per_active_usd: 0.003, per_responded_usd: 0.003, silent_usd: 0.001 }`: Omar's check.
pub fn costs<Tz: TimeZone>(facts: &Facts, today: NaiveDate, zone: &Tz) -> Costs {
    Costs {
        days: periods(Unit::Day, facts, today, zone),
        weeks: periods(Unit::Week, facts, today, zone),
        months: periods(Unit::Month, facts, today, zone),
    }
}

/// The earliest day any period shown can start, as of `today`: what the facts must be read
/// from. The first of the month [`MONTHS`] months back, counting this one: on Oct 21, 2026, Nov
/// 1, 2025, earlier than 30 days or 12 weeks back.
pub fn first_day(today: NaiveDate) -> NaiveDate {
    [Unit::Day, Unit::Week, Unit::Month]
        .into_iter()
        .map(|unit| unit.oldest(today))
        .min()
        .unwrap_or(today)
}

/// A length of period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Day,
    Week,
    Month,
}

impl Unit {
    /// The first day of the period a day is in: Wednesday Oct 21 is its own day, in the week of
    /// Sunday Oct 18 and the month of Oct 1.
    fn start(self, date: NaiveDate) -> NaiveDate {
        match self {
            Unit::Day => date,
            Unit::Week => week_start(date),
            Unit::Month => date.with_day(1).unwrap_or(date),
        }
    }

    /// The first day of the period after the one starting on `start`; `None` past the calendar's
    /// end.
    fn next(self, start: NaiveDate) -> Option<NaiveDate> {
        match self {
            Unit::Day => start.succ_opt(),
            Unit::Week => start.checked_add_days(Days::new(7)),
            Unit::Month => start.checked_add_months(Months::new(1)),
        }
    }

    /// How many periods are shown at most.
    fn limit(self) -> u32 {
        match self {
            Unit::Day => DAYS,
            Unit::Week => WEEKS,
            Unit::Month => MONTHS,
        }
    }

    /// The first day of the oldest period shown at most, as of `today`: 30 days back counting
    /// today, Oct 21 → Sep 22; 12 weeks, → Sunday Aug 2; 12 months, → Nov 1, 2025.
    fn oldest(self, today: NaiveDate) -> NaiveDate {
        let this = self.start(today);
        let back = self.limit().saturating_sub(1);
        let oldest = match self {
            Unit::Day => this.checked_sub_days(Days::new(u64::from(back))),
            Unit::Week => this.checked_sub_days(Days::new(7 * u64::from(back))),
            Unit::Month => this.checked_sub_months(Months::new(back)),
        };
        oldest.unwrap_or(this)
    }
}

/// Every period of `unit` from the one Apify first priced a check in to today's, at most the
/// last [`Unit::limit`], oldest first; none before a priced check.
fn periods<Tz: TimeZone>(unit: Unit, facts: &Facts, today: NaiveDate, zone: &Tz) -> Vec<Period> {
    let period_of = |at: i64| local_date(at, zone).map(|date| unit.start(date));
    let this = unit.start(today);
    let Some(first) = facts
        .charges
        .iter()
        .filter_map(|charge| period_of(charge.at))
        .min()
    else {
        return Vec::new();
    };
    let starts: Vec<NaiveDate> = iter::successors(Some(first), |start| unit.next(*start))
        .take_while(|start| *start <= this)
        .collect();
    let limit = usize::try_from(unit.limit()).unwrap_or(usize::MAX);
    let shown = starts.len().saturating_sub(limit);
    starts
        .into_iter()
        .skip(shown)
        .map(|start| {
            let within = |at: i64| period_of(at) == Some(start);
            let charges: Vec<&Charge> = facts
                .charges
                .iter()
                .filter(|charge| within(charge.at))
                .collect();
            period(
                start,
                &charges,
                &leads_within(facts.posted, within),
                &leads_within(facts.responded, within),
            )
        })
        .collect()
}

// The leads with at least one of `moments`, (the lead's id, when), within a period.
fn leads_within(moments: &[(String, i64)], within: impl Fn(i64) -> bool) -> HashSet<&str> {
    moments
        .iter()
        .filter(|(_, at)| within(*at))
        .map(|(lead_id, _)| lead_id.as_str())
        .collect()
}

// One period's numbers, from its charges and its active and responding leads.
fn period(
    start: NaiveDate,
    charges: &[&Charge],
    active: &HashSet<&str>,
    responded: &HashSet<&str>,
) -> Period {
    let spent_usd: f64 = charges.iter().map(|charge| charge.usd).sum();
    let checked: HashSet<&str> = charges
        .iter()
        .map(|charge| charge.lead_id.as_str())
        .collect();
    Period {
        start: start.format("%Y-%m-%d").to_string(),
        spent_usd,
        checked: count(checked.len()),
        active: count(active.len()),
        responded: count(responded.len()),
        per_active_usd: each(spent_usd, active.len()),
        per_responded_usd: each(spent_usd, responded.len()),
        silent_usd: charges
            .iter()
            .filter(|charge| !active.contains(charge.lead_id.as_str()))
            .map(|charge| charge.usd)
            .sum(),
    }
}

// What was spent, shared among `leads`: $1.20 among 4 is $0.30; `None` among none.
fn each(spent_usd: f64, leads: usize) -> Option<f64> {
    let leads = u32::try_from(leads).ok().filter(|leads| *leads > 0)?;
    Some(spent_usd / f64::from(leads))
}

// A number of leads as a period carries it; it stops at the largest a `u32` holds rather than
// wrapping around.
fn count(leads: usize) -> u32 {
    u32::try_from(leads).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    // Cairo's offset, so a local day differs from the UTC one and a mix-up would show.
    fn zone() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn date(month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, day).unwrap()
    }

    // 2026-`month`-`day` at `hour`:00 in [`zone`], in milliseconds.
    fn at(month: u32, day: u32, hour: u32) -> i64 {
        zone()
            .with_ymd_and_hms(2026, month, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    fn charge(lead_id: &str, at: i64, usd: f64) -> Charge {
        Charge {
            lead_id: lead_id.to_string(),
            at,
            usd,
        }
    }

    fn moment(lead_id: &str, at: i64) -> (String, i64) {
        (lead_id.to_string(), at)
    }

    // The periods' starts and what was spent in each, rounded to the tenth of a cent.
    fn spent(periods: &[Period]) -> Vec<(&str, f64)> {
        periods
            .iter()
            .map(|period| {
                let usd = (period.spent_usd * 1000.0).round() / 1000.0;
                (period.start.as_str(), usd)
            })
            .collect()
    }

    #[test]
    fn counts_a_day_of_spending_against_the_leads_it_brought() {
        // Jane posted and liked the user's comment; Omar posted; Sara and Nada did nothing.
        let charges = [
            charge("jane", at(10, 21, 8), 0.002),
            charge("omar", at(10, 21, 8), 0.002),
            charge("sara", at(10, 21, 8), 0.001),
            charge("nada", at(10, 21, 13), 0.001),
        ];
        let posted = [moment("jane", at(10, 21, 7)), moment("omar", at(10, 21, 6))];
        let responded = [moment("jane", at(10, 21, 12))];
        let facts = Facts {
            charges: &charges,
            posted: &posted,
            responded: &responded,
        };

        let today = costs(&facts, date(10, 21), &zone()).days;

        let [day] = today.as_slice() else {
            panic!("one day: {today:?}");
        };
        assert_eq!(day.start, "2026-10-21");
        assert_eq!((day.checked, day.active, day.responded), (4, 2, 1));
        assert!((day.spent_usd - 0.006).abs() < 1e-12);
        assert_eq!(
            day.per_active_usd.map(|usd| (usd * 1e4).round()),
            Some(30.0)
        );
        assert_eq!(
            day.per_responded_usd.map(|usd| (usd * 1e4).round()),
            Some(60.0)
        );
        assert!((day.silent_usd - 0.002).abs() < 1e-12, "Sara's and Nada's");
    }

    #[test]
    fn has_no_cost_per_lead_without_such_leads() {
        let charges = [charge("sara", at(10, 21, 8), 0.001)];
        let facts = Facts {
            charges: &charges,
            posted: &[],
            responded: &[],
        };

        let today = costs(&facts, date(10, 21), &zone()).days;

        assert_eq!(
            today
                .first()
                .map(|day| (day.per_active_usd, day.per_responded_usd)),
            Some((None, None))
        );
    }

    #[test]
    fn groups_by_local_day_sunday_week_and_calendar_month_from_the_first_priced_check() {
        let charges = [
            // Wednesday Sep 30: September, the week of Sunday Sep 27.
            charge("jane", at(9, 30, 12), 0.1),
            // 01:00 on Sunday Oct 18 in Cairo is still Saturday in UTC: Oct 18, its own week.
            charge("jane", at(10, 18, 1), 0.2),
            // Wednesday Oct 21, today.
            charge("jane", at(10, 21, 8), 0.4),
        ];
        let facts = Facts {
            charges: &charges,
            posted: &[],
            responded: &[],
        };

        let counted = costs(&facts, date(10, 21), &zone());

        assert_eq!(
            spent(&counted.months),
            [("2026-09-01", 0.1), ("2026-10-01", 0.6)]
        );
        assert_eq!(
            spent(&counted.weeks),
            [
                ("2026-09-27", 0.1),
                ("2026-10-04", 0.0),
                ("2026-10-11", 0.0),
                ("2026-10-18", 0.6),
            ]
        );
        // From Sep 30 to Oct 21, every day, those with nothing at 0.
        assert_eq!(counted.days.len(), 22);
        assert_eq!(spent(&counted.days).first(), Some(&("2026-09-30", 0.1)));
        assert_eq!(spent(&counted.days)[18], ("2026-10-18", 0.2));
        assert_eq!(spent(&counted.days).last(), Some(&("2026-10-21", 0.4)));
    }

    #[test]
    fn shows_at_most_the_last_periods() {
        // A check a year before today: 30 days, 12 weeks and 12 months shown, the latest.
        let charges = [charge("jane", at(1, 2, 12) - 365 * 86_400_000, 0.1)];
        let facts = Facts {
            charges: &charges,
            posted: &[],
            responded: &[],
        };

        let counted = costs(&facts, date(10, 21), &zone());

        assert_eq!(counted.days.len(), 30);
        assert_eq!(counted.weeks.len(), 12);
        assert_eq!(counted.months.len(), 12);
        assert_eq!(
            counted.months.first().map(|month| month.start.as_str()),
            Some("2025-11-01")
        );
        assert_eq!(
            counted.days.last().map(|day| day.start.as_str()),
            Some("2026-10-21")
        );
    }

    #[test]
    fn has_no_periods_before_a_priced_check() {
        let posted = [moment("jane", at(10, 21, 7))];
        let facts = Facts {
            charges: &[],
            posted: &posted,
            responded: &[],
        };

        assert_eq!(costs(&facts, date(10, 21), &zone()), Costs::default());
    }

    #[test]
    fn reads_the_facts_from_the_oldest_period_shown() {
        assert_eq!(first_day(date(10, 21)), date(11, 1) - Months::new(12));
        assert_eq!(Unit::Day.oldest(date(10, 21)), date(9, 22));
        assert_eq!(Unit::Week.oldest(date(10, 21)), date(8, 2));
    }
}
