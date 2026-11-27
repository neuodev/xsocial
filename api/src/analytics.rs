//! Analytics (routes.rs): what the desktop's charts are computed from. The desktop counts them
//! with its own pure modules, in the member's local days and weeks (its analytics.rs,
//! analytics/costs.rs, coverage.rs, budget.rs); the API serves their facts, counted here where
//! there could be many (a year of charges, per lead per day), and records the research members
//! run. Every route enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET  /v1/orgs/<org>/analytics/engagement?since=   one's own leads: what became of their activities
//! GET  /v1/orgs/<org>/analytics/costs?since=&offset=  the org's charges, posts and replies per lead per day
//! GET  /v1/orgs/<org>/analytics/coverage?since=     the org's runs by tier, and their checks
//! GET  /v1/orgs/<org>/analytics/usage?since=        what each run spent, the research, the look-ups
//! POST /v1/orgs/<org>/researches                    { "profileUrl": "…", "returned": 7, "costUsd": 0.018, … }
//! ```
//!
//! `since` is a moment in milliseconds; `offset`, the caller's time zone's offset from UTC in
//! minutes (120 in Cairo in winter): which day a moment falls on.

use futures_util::future::{try_join3, try_join4};
use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::leads::canonical_url;

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{build_membership, parse_org_id};
use crate::models::activities::{Collected, LeadDay};
use crate::models::leads::Standing;
use crate::models::lookups::Lookup;
use crate::models::researches::Research;
use crate::models::runs::{Run, Spent};
use crate::models::scrapes::{Charge, Checks};
use crate::models::stages::history::StageMoveCount;
use crate::models::stages::stage::StageCoverage;
use crate::orgs;
use crate::random;

/// The furthest a time zone is from UTC, in minutes: UTC+14 (Kiribati) and UTC−12.
const MAX_OFFSET_MINUTES: i64 = 14 * 60;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Engagement {
    collected: Vec<Collected>,
    standings: Vec<Standing>,
    /// The member's leads counted by the stage each was in at `since` and the one it is in now.
    stage_moves: Vec<StageMoveCount>,
}

#[derive(Serialize)]
struct Costs {
    charges: Vec<Charge>,
    posted: Vec<LeadDay>,
    responded: Vec<LeadDay>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Coverage {
    run_budget_cents: u32,
    runs: Vec<Run>,
    checks: Vec<Checks>,
    /// Each stage's leads now, and how many of them the runs checked since `since`.
    stages: Vec<StageCoverage>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    run_budget_cents: u32,
    runs: Vec<Spent>,
    researches: Vec<Research>,
    lookups: Vec<Lookup>,
}

/// `POST /v1/orgs/<org>/researches`: a research as it ended on the member's desktop.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Researched {
    profile_url: String,
    details: bool,
    posts: u32,
    comments: u32,
    returned: u32,
    #[serde(default)]
    cost_usd: Option<f64>,
}

/// `GET /v1/orgs/<org>/analytics/engagement?since=`: reads, of the user's own leads, what became
/// of each activity collected since a moment, how each lead stands since then, and how many moved
/// from each stage to each other since then.
pub async fn read_engagement(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let member = build_membership(org, &entered.user)?;
    let since_ms = read_since(request)?;
    // The three read at once.
    let (collected, standings, stage_moves) = try_join3(
        call.db.activities().collected(org, &entered.user, since_ms),
        call.db.leads().standings(org, &entered.user, since_ms),
        call.db.stage_history().count_stage_moves(&member, since_ms),
    )
    .await?;
    let engagement = Engagement {
        collected,
        standings,
        stage_moves,
    };
    Ok(http::json(200, &engagement)?)
}

/// `GET /v1/orgs/<org>/analytics/costs?since=&offset=`: reads what checking each of the org's
/// leads cost each day since a moment, and what it brought: their posts and comments, and their
/// replies to the members' comments; each day in the caller's time zone.
pub async fn read_costs(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let since_ms = read_since(request)?;
    let offset_ms = read_offset(request)?;
    // The three read at once.
    let (charges, posted, responded) = try_join3(
        call.db.scrapes().charges_by_day(org, since_ms, offset_ms),
        call.db.activities().posted_by_day(org, since_ms, offset_ms),
        call.db
            .responses()
            .by_leads_by_day(org, since_ms, offset_ms),
    )
    .await?;
    let costs = Costs {
        charges,
        posted,
        responded,
    };
    Ok(http::json(200, &costs)?)
}

/// `GET /v1/orgs/<org>/leads/<lead>/cost`: reads what checking one lead cost, ever, and over how
/// many checks, for its profile; a 404 for a lead not the org's.
pub async fn read_lead_cost(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    call.db
        .leads()
        .get(org, lead)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let lead_cost = call.db.scrapes().lead_cost(org, lead).await?;
    Ok(http::json(200, &lead_cost)?)
}

/// `GET /v1/orgs/<org>/analytics/coverage?since=`: answers how far the run budget went.
///
/// It answers the org's runs since `since` that planned their leads by tier, how many checks
/// each made in each tier and from each source, and the run budget as it is set now.
pub async fn read_coverage(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let org_id = parse_org_id(org)?;
    let since_ms = read_since(request)?;
    // The settings, the runs, their checks and the stages' checks, read at the same time.
    let (org_settings, planned_runs, checks, stage_coverages) = try_join4(
        call.db.settings().read_org(&org_id),
        call.db.runs().planned_since(org, since_ms),
        call.db.scrapes().checks_since(org, since_ms),
        call.db
            .stages()
            .count_checked_leads_by_stage(&org_id, since_ms),
    )
    .await?;
    let coverage = Coverage {
        run_budget_cents: org_settings.run_budget_cents,
        runs: planned_runs,
        checks,
        stages: stage_coverages,
    };
    Ok(http::json(200, &coverage)?)
}

/// `GET /v1/orgs/<org>/analytics/usage?since=`: answers what the org spent on Apify and
/// HarvestAPI since `since`.
///
/// It answers what each run spent, against the run budget as it is set now, the profiles its
/// members researched, and the companies they looked up.
pub async fn read_usage(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let org_id = parse_org_id(org)?;
    let since_ms = read_since(request)?;
    // The settings, the runs, the researches and the look-ups, read at the same time.
    let (org_settings, spent_runs, researches, lookups) = try_join4(
        call.db.settings().read_org(&org_id),
        call.db.runs().spent_since(org, since_ms),
        call.db.researches().since(org, since_ms),
        call.db.lookups().since(org, since_ms),
    )
    .await?;
    let usage = Usage {
        run_budget_cents: org_settings.run_budget_cents,
        runs: spent_runs,
        researches,
        lookups,
    };
    Ok(http::json(200, &usage)?)
}

/// `POST /v1/orgs/<org>/researches`: records a research the user ran on their desktop, as it
/// ended: what it asked for, and what Apify returned and charged. A 400 for what is not a
/// LinkedIn profile, nothing asked, or a negative cost.
pub async fn record_research(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let researched: Researched = http::body(request).await?;
    let Some(profile_url) = canonical_url(&researched.profile_url) else {
        return Err(Refusal::bad_request(format!(
            "Not a LinkedIn profile: {}",
            researched.profile_url
        )));
    };
    if !researched.details && researched.posts == 0 && researched.comments == 0 {
        return Err(Refusal::bad_request(
            "A research asks for details, posts or comments.",
        ));
    }
    if researched
        .cost_usd
        .is_some_and(|usd| !usd.is_finite() || usd < 0.0)
    {
        return Err(Refusal::bad_request("A cost is a number, 0 or more."));
    }
    let research = Research {
        id: random::id()?,
        member_id: entered.user,
        profile_url,
        details: researched.details,
        posts: researched.posts,
        comments: researched.comments,
        returned: researched.returned,
        cost_usd: researched.cost_usd,
        created_at: call.now,
    };
    call.db.researches().add(org, &research, call.now).await?;
    Ok(http::json(201, &research)?)
}

/// Reads the `?since=` asked for: a moment in milliseconds, or a 400.
fn read_since(request: &Request) -> Result<i64, Refusal> {
    http::query(request, "since")?
        .and_then(|since_text| since_text.parse::<i64>().ok())
        .filter(|since_ms| *since_ms >= 0)
        .ok_or_else(|| Refusal::bad_request("Give `since`, a moment in milliseconds."))
}

/// Reads the `?offset=` asked for, in minutes from UTC, as milliseconds: 0 when none is; a 400
/// past any time zone's.
fn read_offset(request: &Request) -> Result<i64, Refusal> {
    let Some(offset_text) = http::query(request, "offset")? else {
        return Ok(0);
    };
    let offset_minutes = offset_text
        .parse::<i64>()
        .ok()
        .filter(|minutes| minutes.abs() <= MAX_OFFSET_MINUTES)
        .ok_or_else(|| {
            Refusal::bad_request("`offset` is minutes from UTC, at most 14 hours either way.")
        })?;
    Ok(offset_minutes * 60_000)
}
