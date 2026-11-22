//! The routes of visits (docs/visits.md): the LinkedIn pages each member's account viewed, and
//! the limits the org set for each LinkedIn plan. Every route enters the org first
//! (orgs.rs, `enter`), so anyone outside it gets a 404.
//!
//! ```text
//! POST /v1/orgs/<org>/visits                   { "visits": [{ "id", "url", "source", "origin", "visitedAt" }] }
//! GET  /v1/orgs/<org>/me/visits                the user's counts, limits, levels and 30 days
//! GET  /v1/orgs/<org>/members/<user>/visits    the same for another member (admins)
//! GET  /v1/orgs/<org>/visit-limits             each plan's limits
//! PUT  /v1/orgs/<org>/visit-limits/<plan>      { "day": 300, "week": 1500, "month": null } (admins)
//! ```
//!
//! The rules that decide something (which visits are kept, how the counts add up, which day a
//! visit falls on) are pure functions, tested below without a database.

use chrono::TimeZone;
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::ids::{Membership, VisitId};
use xsocial_core::leads::canonical_url;
use xsocial_core::pacing::{self, Day};
use xsocial_core::visits::{
    DayProfileCounts, LINKEDIN_PLANS, LinkedinPlan, MemberVisits, Period, PlanLimits,
    PlanLimitsSummary, SourceCounts, VISIT_DAYS_KEPT, VisitKind, VisitLimits, VisitOrigin,
    VisitSource, canonicalize_page_url, check_visit_limits, choose_visit_limits, classify_page,
    compute_default_limits, estimate_daily_profiles, sum_profiles, weigh_profiles,
};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::ids::{build_membership, parse_org_id};
use crate::models::visits::visit::{ChartSpan, NewVisit, PeriodStarts, SliceProfileCount};
use crate::orgs;
use crate::settings::admin;

/// The most visits one request records. The extension sends 20 at a time, and up to 500 queued
/// while the app was unreachable, in requests of at most this many.
const MAX_VISITS: usize = 100;

/// How many days the chart shows, today included.
const CHART_DAYS: usize = 30;

/// How long each slice the chart's counts are read in is, in milliseconds: 15 minutes. Every
/// time zone's midnight falls on a quarter hour (UTC+5:30, UTC+5:45), so each slice belongs to
/// one day, whatever the member's zone.
const SLICE_MS: i32 = 15 * 60 * 1000;

/// `POST /v1/orgs/<org>/visits`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SentVisits {
    visits: Vec<SentVisit>,
}

/// A visit as the extension sends it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SentVisit {
    /// The UUID the extension made for it.
    id: VisitId,
    /// The page's address, as Chrome loaded it.
    url: String,
    source: VisitSource,
    /// Where in Xsocial the page was opened from; none for the member's own visits.
    #[serde(default)]
    origin: Option<VisitOrigin>,
    /// When Chrome loaded the page, in milliseconds.
    visited_at: i64,
}

/// A visit to record, as [`keep_visits`] makes it from a [`SentVisit`].
#[derive(Debug, PartialEq, Eq)]
struct KeptVisit {
    id: VisitId,
    source: VisitSource,
    origin: Option<VisitOrigin>,
    kind: VisitKind,
    /// The page's stored address: for profiles, posts and companies only.
    url: Option<String>,
    visited_at: i64,
}

/// What [`keep_visits`] needs to know about the member.
struct Keeping<'a> {
    /// Whether their own browsing is counted.
    count_browsing: bool,
    /// Their own LinkedIn profile, as leads are stored, when Publora gives it.
    own_profile: Option<&'a str>,
}

/// `POST /v1/orgs/<org>/visits`'s answer: how many visits were new.
#[derive(Serialize)]
struct Recorded {
    recorded: usize,
}

/// `GET …/visit-limits`'s answer: every plan, in the order the settings list them.
#[derive(Serialize)]
struct PlanLimitsList {
    plans: Vec<PlanLimitsSummary>,
}

/// `POST /v1/orgs/<org>/visits`: records the visits the extension sends for the user, and those
/// the window opened in the browser, and answers how many were new.
///
/// - A visit already recorded (the same id) isn't counted again.
/// - The window's open and the extension's record of that page loading are one view, kept as
///   Xsocial's (models/visits/visit.rs, `OPEN_LOADS_WITHIN_MS`).
/// - The user's own visits are left out while they don't count their browsing.
/// - The user's own profile is never a visit, and neither is a page off LinkedIn.
/// - Their visits older than 90 days are deleted in the same batch.
///
/// More than 100 visits at once is refused with a 400. When no visit was new, the org's
/// desktops aren't told anything changed.
pub async fn record(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let sent_visits: SentVisits = http::body(request).await?;
    if sent_visits.visits.len() > MAX_VISITS {
        return Err(Refusal::bad_request(format!(
            "Send at most {MAX_VISITS} visits at once."
        )));
    }
    let membership = build_membership(org, &entered.user)?;
    let member_settings = call.db.settings().read_member(&membership).await?;
    let own_profile =
        find_own_profile(call, org, member_settings.publora_platform.as_deref()).await?;
    let keeping = Keeping {
        count_browsing: member_settings.count_browsing,
        own_profile: own_profile.as_deref(),
    };
    let kept_visits = keep_visits(sent_visits.visits, &keeping);

    // Every kept visit, then the member's own loads each of Xsocial's stands for, then the sweep
    // of the user's old visits, in one batch: all of it is saved, or none.
    let visits_table = call.db.visits();
    let new_visits: Vec<NewVisit> = kept_visits
        .iter()
        .map(|kept_visit| NewVisit {
            id: &kept_visit.id,
            source: kept_visit.source,
            origin: kept_visit.origin,
            kind: kept_visit.kind,
            url: kept_visit.url.as_deref(),
            visited_at: kept_visit.visited_at,
        })
        .collect();
    let mut record_statements = new_visits
        .iter()
        .map(|new_visit| visits_table.prepare_record(&membership, new_visit, call.now))
        .collect::<worker::Result<Vec<_>>>()?;
    for new_visit in &new_visits {
        if let Some(merge_statement) =
            visits_table.prepare_merge_own_loads(&membership, new_visit)?
        {
            record_statements.push(merge_statement);
        }
    }
    let kept_before = call.now - VISIT_DAYS_KEPT * Period::Day.to_duration_ms();
    record_statements.push(visits_table.prepare_delete_before(&membership, kept_before)?);
    let record_results = call.db.batch_results(record_statements).await?;

    // How many inserts saved a row: the sweep, last, isn't counted.
    let mut recorded = 0;
    for record_result in record_results.iter().take(kept_visits.len()) {
        recorded += crate::models::changes(record_result)?;
    }
    http::unchanged_if(recorded == 0, http::json(200, &Recorded { recorded })?)
}

/// `GET /v1/orgs/<org>/me/visits`: answers the user's own visits ([`MemberVisits`]).
pub async fn read_mine(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let membership = build_membership(org, &entered.user)?;
    answer_visits(call, &membership).await
}

/// The member a route names: `/v1/orgs/<org>/members/<user>/…`.
pub struct MemberAt<'a> {
    /// The org the route is in.
    pub org: &'a str,
    /// The member's user id.
    pub user: &'a str,
}

/// The plan a route names: `/v1/orgs/<org>/visit-limits/<plan>`.
pub struct PlanAt<'a> {
    /// The org the route is in.
    pub org: &'a str,
    /// The plan's text, such as "premium", not checked yet.
    pub plan: &'a str,
}

/// `GET /v1/orgs/<org>/members/<user>/visits`: answers another member's visits, for an admin.
/// It holds counts only, never the pages they viewed. A member who isn't an admin is refused
/// with a 403, and a user who isn't a member of the org with a 404.
pub async fn read_member(
    member_at: &MemberAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, member_at.org).await?;
    admin(&entered)?;
    if call
        .db
        .members()
        .role(member_at.org, member_at.user)
        .await?
        .is_none()
    {
        return Err(Refusal::not_found());
    }
    let membership = build_membership(member_at.org, member_at.user)?;
    answer_visits(call, &membership).await
}

/// `GET /v1/orgs/<org>/visit-limits`: answers every plan's limits ([`PlanLimitsList`]).
pub async fn read_limits(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    answer_limits(call, org).await
}

/// `PUT /v1/orgs/<org>/visit-limits/<plan>`: sets one plan's three limits, for an admin, and
/// answers every plan's limits.
///
/// Each limit is a whole number from 1, or `null` to stop warning in that period. A limit of 0
/// is refused with a 400, a plan that doesn't exist with a 404, and a member who isn't an admin
/// with a 403.
pub async fn set_limits(
    plan_at: &PlanAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, plan_at.org).await?;
    admin(&entered)?;
    let chosen_plan = parse_plan(plan_at.plan)?;
    let new_limits: VisitLimits = http::body(request).await?;
    if let Some(problem) = check_visit_limits(&new_limits) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let plan_limits = PlanLimits {
        plan: chosen_plan,
        limits: new_limits,
    };
    call.db
        .visit_limits()
        .prepare_set(&parse_org_id(plan_at.org)?, &plan_limits, call.now)?
        .run()
        .await?;
    answer_limits(call, plan_at.org).await
}

// --- What the routes share ------------------------------------------------------------------

/// Answers `membership`'s member's visits: their counts in each period, their limits and
/// levels, the breakdown by kind, and the last 30 days in their time zone.
async fn answer_visits(call: &Call<'_>, membership: &Membership) -> Result<Response, Refusal> {
    // Their settings first: their time zone decides which 30 days the chart reads.
    let member_settings = call.db.settings().read_member(membership).await?;
    let zone = member_settings.parse_zone();
    let chart_days = list_chart_days(call.now, &zone);
    let chart_span = ChartSpan {
        since: chart_days
            .first()
            .map_or(call.now, |first_day| first_day.start),
        slice_ms: SLICE_MS,
    };
    let period_starts = find_period_starts(call.now);

    // The org's limits, the counts by kind, and the chart's slices, read at the same time.
    let visits_table = call.db.visits();
    let (org_limits, visit_counts_of_kinds, slice_counts) = futures_util::future::try_join3(
        call.db.visit_limits().read_all(&membership.org),
        visits_table.count_by_kind(membership, &period_starts),
        visits_table.count_profiles_by_slice(membership, &chart_span),
    )
    .await?;

    let limits = choose_visit_limits(member_settings.linkedin_plan, &org_limits);
    let profiles = sum_profiles(&visit_counts_of_kinds);
    let member_visits = MemberVisits {
        plan: member_settings.linkedin_plan,
        count_browsing: member_settings.count_browsing,
        profiles,
        limits,
        levels: weigh_profiles(&profiles, &limits),
        by_kind: visit_counts_of_kinds,
        days: group_into_days(&slice_counts, &chart_days, &zone),
    };
    Ok(http::json(200, &member_visits)?)
}

/// Answers every plan's limits: the org's for each plan it set, the starting ones for the rest.
async fn answer_limits(call: &Call<'_>, org: &str) -> Result<Response, Refusal> {
    let org_limits = call.db.visit_limits().read_all(&parse_org_id(org)?).await?;
    let plans = LINKEDIN_PLANS
        .into_iter()
        .map(|plan| PlanLimitsSummary {
            plan,
            limits: choose_visit_limits(Some(plan), &org_limits),
            is_set: org_limits
                .iter()
                .any(|plan_limits| plan_limits.plan == plan),
            start: compute_default_limits(plan),
            estimate_per_day: estimate_daily_profiles(plan),
        })
        .collect();
    Ok(http::json(200, &PlanLimitsList { plans })?)
}

/// Finds the member's own LinkedIn profile: the profile of their Publora identity, the account
/// they chose (`publora_platform`), in the form leads are stored in. `None` before they chose
/// one, or when Publora gave no profile for it.
async fn find_own_profile(
    call: &Call<'_>,
    org: &str,
    platform: Option<&str>,
) -> Result<Option<String>, Refusal> {
    let Some(platform_id) = platform else {
        return Ok(None);
    };
    let accounts = call.db.socials().list(org).await?;
    Ok(accounts
        .into_iter()
        .find(|account| account.platform_id == platform_id)
        .and_then(|account| account.profile_url)
        .and_then(|profile_url| canonical_url(&profile_url)))
}

/// Parses the plan a path names: "sales-navigator" → `LinkedinPlan::SalesNavigator`. A name
/// that is no plan is refused with a 404.
fn parse_plan(plan: &str) -> Result<LinkedinPlan, Refusal> {
    serde_json::from_value(serde_json::Value::String(plan.to_string()))
        .map_err(|_| Refusal::not_found())
}

/// Decides which of the visits the extension sent are recorded, and works out each one's kind
/// and stored address.
///
/// - A page off LinkedIn is left out.
/// - The member's own visits are left out while they don't count their browsing.
/// - The member's own profile is left out: viewing it isn't viewing someone else's data.
/// - A visit of the member's own has no origin, whatever was sent.
///
/// For example, with browsing counted and their profile `…/in/sara-ali`: Xsocial's visit of
/// `…/in/Mo-Salah/details/` is kept as a `profile` at `https://www.linkedin.com/in/mo-salah`;
/// their own visit of `…/in/sara-ali/` is left out; their own people search is kept as a
/// `search` with no address.
fn keep_visits(sent_visits: Vec<SentVisit>, keeping: &Keeping) -> Vec<KeptVisit> {
    sent_visits
        .into_iter()
        .filter_map(|sent_visit| {
            let kind = classify_page(&sent_visit.url)?;
            if sent_visit.source == VisitSource::Own && !keeping.count_browsing {
                return None;
            }
            let url = canonicalize_page_url(kind, &sent_visit.url);
            let is_own_profile = kind == VisitKind::Profile
                && keeping.own_profile.is_some()
                && url.as_deref() == keeping.own_profile;
            if is_own_profile {
                return None;
            }
            let origin = match sent_visit.source {
                VisitSource::Xsocial => sent_visit.origin,
                VisitSource::Own => None,
            };
            Some(KeptVisit {
                id: sent_visit.id,
                source: sent_visit.source,
                origin,
                kind,
                url,
                visited_at: sent_visit.visited_at,
            })
        })
        .collect()
}

/// Works out when the last day, week and month began, at `now`: 1, 7 and 30 days before it.
fn find_period_starts(now: i64) -> PeriodStarts {
    PeriodStarts {
        day: now - Period::Day.to_duration_ms(),
        week: now - Period::Week.to_duration_ms(),
        month: now - Period::Month.to_duration_ms(),
    }
}

/// Lists the chart's 30 local days in `zone`, oldest first, ending with the day `now` falls on.
/// Each day runs from its midnight to the next, so a day the clocks change on is 23 or 25
/// hours long.
fn list_chart_days(now: i64, zone: &Tz) -> Vec<Day> {
    let mut chart_days = vec![pacing::day_of(now, zone)];
    while chart_days.len() < CHART_DAYS {
        // The day before the earliest so far: the one its first moment's previous millisecond
        // falls on.
        let Some(earliest_day) = chart_days.last() else {
            break;
        };
        let day_before = pacing::day_of(earliest_day.start - 1, zone);
        chart_days.push(day_before);
    }
    chart_days.reverse();
    chart_days
}

/// Groups the chart's 15-minute slices into `chart_days`, adding each slice's profiles to the
/// day it begins in, from its source. A day with no visits shows 0 and 0.
///
/// For example, in Cairo (UTC+2), a slice beginning at 22:30 UTC on 21 November is 00:30 on 22
/// November there, so its profiles count on "2026-11-22".
fn group_into_days(
    slice_counts: &[SliceProfileCount],
    chart_days: &[Day],
    zone: &Tz,
) -> Vec<DayProfileCounts> {
    chart_days
        .iter()
        .map(|chart_day| {
            let mut day_counts = SourceCounts::default();
            for slice_count in slice_counts {
                let slice_start = slice_count.slice * i64::from(SLICE_MS);
                if !chart_day.holds(slice_start) {
                    continue;
                }
                match slice_count.source {
                    VisitSource::Xsocial => day_counts.xsocial += slice_count.count,
                    VisitSource::Own => day_counts.own += slice_count.count,
                }
            }
            DayProfileCounts {
                date: format_local_date(chart_day.start, zone),
                xsocial: day_counts.xsocial,
                own: day_counts.own,
            }
        })
        .collect()
}

/// Formats the local date of the moment `at` in `zone`, such as "2026-11-22". An instant the
/// zone can't place (which a day's start never is) gives an empty date.
fn format_local_date(at: i64, zone: &Tz) -> String {
    zone.timestamp_millis_opt(at)
        .single()
        .map(|local| local.date_naive().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 12:00 UTC on 22 November 2026, in milliseconds.
    const NOON_MS: i64 = 1_795_348_800_000;
    const HOUR_MS: i64 = 60 * 60 * 1000;

    /// Builds a visit as the extension sends it.
    fn send_visit(url: &str, source: VisitSource) -> SentVisit {
        SentVisit {
            id: VisitId::parse("v1").unwrap(),
            url: url.to_string(),
            source,
            origin: Some(VisitOrigin::Window),
            visited_at: NOON_MS,
        }
    }

    #[test]
    fn keeps_linkedin_pages_with_their_stored_address() {
        let keeping = Keeping {
            count_browsing: true,
            own_profile: Some("https://www.linkedin.com/in/sara-ali"),
        };
        let kept_visits = keep_visits(
            vec![
                send_visit(
                    "https://www.linkedin.com/in/Mo-Salah/details/",
                    VisitSource::Xsocial,
                ),
                send_visit(
                    "https://www.linkedin.com/search/results/people/?keywords=cto",
                    VisitSource::Own,
                ),
                send_visit("https://example.com/in/mo-salah", VisitSource::Own),
            ],
            &keeping,
        );

        assert_eq!(
            kept_visits
                .iter()
                .map(|kept_visit| (
                    kept_visit.kind,
                    kept_visit.url.as_deref(),
                    kept_visit.origin
                ))
                .collect::<Vec<_>>(),
            [
                (
                    VisitKind::Profile,
                    Some("https://www.linkedin.com/in/mo-salah"),
                    Some(VisitOrigin::Window)
                ),
                (VisitKind::Search, None, None),
            ],
            "the search is the member's own, so it has no origin; the page off LinkedIn is left out"
        );
    }

    #[test]
    fn leaves_out_the_members_own_profile_and_uncounted_browsing() {
        let counting = Keeping {
            count_browsing: true,
            own_profile: Some("https://www.linkedin.com/in/sara-ali"),
        };
        let not_counting = Keeping {
            count_browsing: false,
            own_profile: None,
        };

        assert!(
            keep_visits(
                vec![send_visit(
                    "https://www.linkedin.com/in/sara-ali/",
                    VisitSource::Own
                )],
                &counting
            )
            .is_empty(),
            "their own profile"
        );
        assert!(
            keep_visits(
                vec![send_visit(
                    "https://www.linkedin.com/feed/",
                    VisitSource::Own
                )],
                &not_counting
            )
            .is_empty(),
            "their own browsing, not counted"
        );
        assert_eq!(
            keep_visits(
                vec![send_visit(
                    "https://www.linkedin.com/in/mo-salah",
                    VisitSource::Xsocial
                )],
                &not_counting
            )
            .len(),
            1,
            "Xsocial's visits always count"
        );
    }

    #[test]
    fn lists_thirty_local_days_ending_today() {
        let cairo: Tz = "Africa/Cairo".parse().unwrap();

        let chart_days = list_chart_days(NOON_MS, &cairo);

        assert_eq!(chart_days.len(), CHART_DAYS);
        assert!(chart_days.last().unwrap().holds(NOON_MS), "today is last");
        assert_eq!(
            format_local_date(chart_days.first().unwrap().start, &cairo),
            "2026-10-24"
        );
        assert!(
            chart_days
                .windows(2)
                .all(|pair| pair[0].end == pair[1].start),
            "each day ends where the next begins"
        );
    }

    #[test]
    fn counts_each_slice_on_the_members_local_day() {
        let cairo: Tz = "Africa/Cairo".parse().unwrap();
        let chart_days = list_chart_days(NOON_MS, &cairo);
        // 22:30 UTC on 21 November is 00:30 on 22 November in Cairo (UTC+2).
        let after_cairo_midnight = (NOON_MS - 13 * HOUR_MS - HOUR_MS / 2) / i64::from(SLICE_MS);
        let slice_counts = [
            SliceProfileCount {
                slice: after_cairo_midnight,
                source: VisitSource::Own,
                count: 3,
            },
            SliceProfileCount {
                slice: NOON_MS / i64::from(SLICE_MS),
                source: VisitSource::Xsocial,
                count: 5,
            },
        ];

        let day_counts = group_into_days(&slice_counts, &chart_days, &cairo);

        assert_eq!(
            day_counts.last(),
            Some(&DayProfileCounts {
                date: "2026-11-22".to_string(),
                xsocial: 5,
                own: 3,
            })
        );
        assert_eq!(
            day_counts
                .iter()
                .rev()
                .nth(1)
                .map(|day_count| (day_count.xsocial, day_count.own)),
            Some((0, 0)),
            "the day before had none"
        );
    }

    #[test]
    fn names_only_the_three_plans() {
        assert_eq!(
            parse_plan("sales-navigator").unwrap(),
            LinkedinPlan::SalesNavigator
        );
        assert_eq!(parse_plan("enterprise").unwrap_err().status, 404);
    }
}
