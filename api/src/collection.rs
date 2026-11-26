//! Collection (routes.rs): the runs a member's desktop makes over the org's leads, the scrapes it
//! reports as it checks each lead on Apify, and what they found (docs/cloud.md, §4, "The
//! desktop's long work"). The desktop keeps Apify and reading its items (its sources.rs); the
//! API keeps the runs, deduplicates and stores what they found, and keeps each scrape's items as
//! collected in R2. Every route enters the org first (orgs.rs, `enter`): a 404 for anyone
//! outside it.
//!
//! A run, from one desktop:
//!
//! ```text
//! GET  /v1/orgs/<org>/runs/candidates          the leads, to plan the run (on the desktop)
//! POST /v1/orgs/<org>/runs                     { "slot": "2026-10-22T08:00", "planned": 12, … }
//! POST /v1/orgs/<org>/runs/<run>/scrapes       { "leadId": "…", "source": "posts", "tier": … }
//! POST /v1/orgs/<org>/scrapes/<id>/apify       { "apifyRunId": "…" }
//! POST /v1/orgs/<org>/scrapes/<id>/results     { "costUsd": 0.0041, "activities": [ … ], … }
//!   or /v1/orgs/<org>/scrapes/<id>/fail        { "error": "Apify failed: …", "costUsd": … }
//! POST /v1/orgs/<org>/runs/<run>/lease         every minute, between them
//! POST /v1/orgs/<org>/runs/<run>/finish
//! ```
//!
//! An org runs one run at a time, and a slot only while it is due, however many desktops try at
//! once. Only the member whose desktop started a run reports into it. Each report, and the hold
//! its desktop sends every minute, holds the run another 5 minutes; a run silent for longer was
//! cut short. Every route reading whether a run is under way (the runs, one run, its scrapes,
//! starting a run or a scrape, holding one) ends such runs first (`end_expired`), at their last
//! report, so none reads as running past its lease, and a desktop back too late is refused.

use futures_util::future::{join, try_join};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use worker::{Request, Response};
use xsocial_core::activities::Kind;
use xsocial_core::engagements::Reaction;
use xsocial_core::media;
use xsocial_core::priority::Tier;
use xsocial_core::runs::Status;
use xsocial_core::scrapes::{Source, Status as ScrapeStatus};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::activities::{Counts, NewActivity};
use crate::models::leads::Seen;
use crate::models::members::Role;
use crate::models::proposals::Opening;
use crate::models::runs::{NewRun, Run, Tiers};
use crate::models::scrapes::{NewScrape, Scrape};
use crate::orgs::{self, Entered};
use crate::random;

/// The most activities one scrape reports: the desktop asks Apify for 30 at most.
const MAX_ACTIVITIES: usize = 100;

/// The longest error a failed scrape keeps, in characters.
const MAX_ERROR: usize = 2000;

/// `POST /v1/orgs/<org>/runs`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StartRun {
    /// The schedule slot, for a scheduled run: "2026-10-22T08:00".
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    planned: Option<u32>,
    #[serde(default)]
    planned_tiers: Option<Tiers>,
}

/// `POST /v1/orgs/<org>/runs/<run>/scrapes`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StartScrape {
    lead_id: String,
    source: Source,
    #[serde(default)]
    tier: Option<Tier>,
}

/// `POST /v1/orgs/<org>/scrapes/<id>/apify`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct OnApify {
    apify_run_id: String,
}

/// `POST /v1/orgs/<org>/scrapes/<id>/fail`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Failure {
    error: String,
    /// What Apify charged for it, as far as the desktop knows.
    #[serde(default)]
    cost_usd: Option<f64>,
}

/// `POST /v1/orgs/<org>/scrapes/<id>/results`: what a scrape found of its lead, each activity as
/// the desktop read it from its Apify item (its sources::read), the item itself with it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Results {
    cost_usd: f64,
    /// What the items showed of the lead.
    #[serde(default)]
    lead: LeadSeen,
    /// Whether this was the lead's first check, which looks its latest post up.
    #[serde(default)]
    looked_up: bool,
    activities: Vec<Found>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LeadSeen {
    name: Option<String>,
    picture_url: Option<String>,
    headline: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Found {
    kind: Kind,
    external_id: String,
    url: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    occurred_at: Option<i64>,
    #[serde(default)]
    target: Option<TargetSeen>,
    #[serde(default)]
    engagement: Option<EngagementSeen>,
    /// The Apify item, as received.
    raw: Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TargetSeen {
    url: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    author_picture: Option<String>,
    #[serde(default)]
    author_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EngagementSeen {
    reactions: i64,
    comments: i64,
    shares: i64,
    kinds: Vec<KindSeen>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KindSeen {
    reaction: Reaction,
    count: i64,
}

/// The answer of `GET …/runs/candidates`: `{ "leads": [ … ] }`.
#[derive(Serialize)]
struct LeadsToCheck {
    leads: Vec<crate::models::runs::LeadToCheck>,
}

/// `GET /v1/orgs/<org>/runs/candidates`: the leads a run may check, for the desktop to order
/// (its priority.rs) and check as far as the budget goes. The path keeps its first name, which
/// every installed desktop calls.
pub async fn list_leads_to_check(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let candidate_leads = call.db.runs().list_leads_to_check(org, call.now).await?;
    Ok(http::json(
        200,
        &LeadsToCheck {
            leads: candidate_leads,
        },
    )?)
}

/// `POST /v1/orgs/<org>/runs`: starts a run on the user's desktop, for a slot or now. A 409 when
/// another run of the org is under way, or the slot isn't due (succeeded already, tried three
/// times, or tried less than 15 minutes ago). A run whose desktop went silent is failed first.
pub async fn start(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: StartRun = http::body(request).await?;
    if let Some(slot) = body.slot.as_deref()
        && !is_slot(slot)
    {
        return Err(Refusal::bad_request(
            "A slot is a date and a time of day: 2026-10-22T08:00.",
        ));
    }

    let id = random::id()?;
    let new = NewRun {
        id: &id,
        by: &entered.user,
        slot: body.slot.as_deref(),
        planned: body.planned,
        planned_tiers: body.planned_tiers,
    };
    let runs = call.db.runs();
    let mut statements = runs.end_expired(org, call.now)?;
    statements.push(runs.start(org, &new, call.now)?);
    let results = call.db.batch_results(statements).await?;
    let started = match results.last() {
        Some(result) => crate::models::changes(result)? > 0,
        None => false,
    };

    if !started {
        if runs.running(org).await?.is_some() {
            return Err(Refusal::new(409, "A run is under way already."));
        }
        return Err(Refusal::new(409, "This slot isn't due."));
    }
    let run = runs
        .get(org, &id)
        .await?
        .ok_or_else(|| Refusal::internal("a run just started is missing"))?;
    Ok(http::json(201, &run)?)
}

/// `GET /v1/orgs/<org>/runs?from=&limit=`: a page of the runs, the latest first.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let asked = http::page(request)?;
    end_expired(call, org).await?;
    let page = call
        .db
        .runs()
        .page(org, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/runs/<id>`: one run.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    end_expired(call, org).await?;
    let run = call
        .db
        .runs()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &run)?)
}

/// `POST /v1/orgs/<org>/runs/<id>/lease`: the user's desktop is still at its run, between the
/// scrapes it reports: holds it another lease (models/runs.rs, `LEASE_MS`). A 409 when the run
/// ended, its lease having run out first, which stops the desktop.
pub async fn hold(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    end_expired(call, org).await?;
    let run = own_run(call, &entered, org, id).await?;
    if run.status != Status::Running {
        return Err(Refusal::new(409, "This run has ended already."));
    }
    call.db
        .batch(vec![call.db.runs().renew(org, id, call.now)?])
        .await?;
    Ok(http::json(200, &run)?)
}

/// `POST /v1/orgs/<org>/runs/<id>/finish`: ends a run; its scrapes still running fail, and its
/// status comes from its scrapes (models/runs.rs, `finish`). Its desktop ends it as its checks
/// are done; its member or an admin may end it by hand (Runs, "End run"), one stuck on a computer
/// that quit, whose desktop then finds it ended and stops. A 403 for another member's run to a
/// member, a 409 when it ended already.
pub async fn finish(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    end_expired(call, org).await?;
    let run = call
        .db
        .runs()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    if run.started_by != entered.user && entered.role != Role::Admin {
        return Err(Refusal::new(
            403,
            "This run is another member's: they or an admin can end it.",
        ));
    }
    if run.status != Status::Running {
        return Err(Refusal::new(409, "This run has ended already."));
    }

    call.db
        .batch(call.db.runs().finish(org, id, call.now)?)
        .await?;
    let run = call
        .db
        .runs()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &run)?)
}

/// `GET /v1/orgs/<org>/runs/<id>/scrapes?from=&limit=`: a page of a run's scrapes, in the order
/// they started.
pub async fn scrapes(
    org: &str,
    run: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    end_expired(call, org).await?;
    call.db
        .runs()
        .get(org, run)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let asked = http::page(request)?;
    let page = call
        .db
        .scrapes()
        .page(org, run, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `POST /v1/orgs/<org>/runs/<run>/scrapes`: starts checking a lead's source in the user's run
/// under way. A 409 when the run ended, or checked that lead's source already.
pub async fn start_scrape(
    org: &str,
    run: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: StartScrape = http::body(request).await?;
    // A desktop back after its lease ran out (asleep, offline) finds its run ended: a 409, which
    // stops it, rather than its run brought back to life.
    end_expired(call, org).await?;
    // The run and the lead read at once, refused in this order: whose the run is, whether it
    // still runs, then the lead.
    let (owned, lead) = join(
        own_run(call, &entered, org, run),
        call.db.leads().get(org, &body.lead_id),
    )
    .await;
    if owned?.status != Status::Running {
        return Err(Refusal::new(409, "This run has ended already."));
    }
    lead?.ok_or_else(Refusal::not_found)?;

    let id = random::id()?;
    let new = NewScrape {
        id: &id,
        run,
        lead: &body.lead_id,
        source: body.source,
        tier: body.tier,
    };
    if !call.db.scrapes().start(org, &new, call.now).await? {
        return Err(Refusal::new(
            409,
            "This run has ended, or has checked this lead's source already.",
        ));
    }
    // The run heard from, and the scrape read back, at once.
    let ((), scrape) = try_join(
        call.db
            .batch(vec![call.db.runs().renew(org, run, call.now)?]),
        call.db.scrapes().get(org, &id),
    )
    .await?;
    let scrape = scrape.ok_or_else(|| Refusal::internal("a scrape just started is missing"))?;
    Ok(http::json(201, &scrape)?)
}

/// `POST /v1/orgs/<org>/scrapes/<id>/apify`: records the Apify run a scrape became.
pub async fn on_apify(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: OnApify = http::body(request).await?;
    let scrape = running_scrape(call, &entered, org, id).await?;
    let apify_run = body.apify_run_id.trim();
    if apify_run.is_empty() {
        return Err(Refusal::bad_request("Say which Apify run it is."));
    }

    let db = call.db;
    db.batch(vec![
        db.scrapes().started_on_apify(org, id, apify_run)?,
        db.runs().renew(org, &scrape.run_id, call.now)?,
    ])
    .await?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/scrapes/<id>/fail`: a scrape failed, saying why, with what it cost.
pub async fn fail(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Failure = http::body(request).await?;
    let scrape = running_scrape(call, &entered, org, id).await?;
    let error = body.error.trim();
    if error.is_empty() {
        return Err(Refusal::bad_request("Say why the scrape failed."));
    }
    let error: String = error.chars().take(MAX_ERROR).collect();
    let cost_usd = body.cost_usd.map(cost).transpose()?;

    let db = call.db;
    db.batch(vec![
        db.scrapes().fail(org, id, &error, cost_usd, call.now)?,
        db.runs().renew(org, &scrape.run_id, call.now)?,
    ])
    .await?;
    answer_scrape(call, org, id).await
}

/// `POST /v1/orgs/<org>/scrapes/<id>/results`: what a scrape found. Its items go to R2 as one
/// bundle, then in one batch: the activities new to the lead are stored (one seen before stays as
/// it is), each new post and comment gets a proposal for the lead's owner to write, every post's
/// counts are set as now seen, what the items showed of the lead is remembered, and the scrape
/// succeeds with how many it found, and how many were new. Sent again
/// once it landed (the answer lost on the way back), it is refused with a 409, as the scrape has
/// ended: what it found is stored already. Cut short before its batch, it can be sent again: the
/// bundle is the same, and no activity is stored twice.
pub async fn results(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Results = http::body(request).await?;
    let scrape = running_scrape(call, &entered, org, id).await?;
    let cost_usd = cost(body.cost_usd)?;
    let found = checked(body.activities)?;

    let bundle: Map<String, Value> = found
        .iter()
        .map(|found| (item_key(found.kind, &found.external_id), found.raw.clone()))
        .collect();
    let bundle = serde_json::to_string(&bundle)
        .map_err(|error| Refusal::internal(format!("a scrape's bundle: {error}")))?;
    call.files
        .put(bundle_key(org, id), bundle)
        .execute()
        .await?;

    let mut new = Vec::with_capacity(found.len());
    for found in &found {
        new.push(activity(found, random::id()?));
    }
    // A proposal's id for each post and comment, used only if it is new to the lead.
    let mut openings = Vec::new();
    for activity in new
        .iter()
        .filter(|activity| activity.kind != Kind::Reaction)
    {
        openings.push(Opening {
            activity: activity.id.clone(),
            proposal: random::id()?,
        });
    }
    let counts: Vec<Counts> = found.iter().filter_map(counts).collect();
    let seen = Seen {
        name: clean(body.lead.name),
        picture_url: clean(body.lead.picture_url),
        headline: clean(body.lead.headline),
        looked_up: body.looked_up,
    };

    let db = call.db;
    let mut statements = vec![
        db.activities()
            .record(org, &scrape.lead_id, id, &new, call.now)?,
        db.proposals().open(org, id, &openings, call.now)?,
    ];
    if !counts.is_empty() {
        statements.push(
            db.activities()
                .count(org, &scrape.lead_id, &counts, call.now)?,
        );
    }
    statements.extend([
        db.leads()
            .remember_scrape(org, &scrape.lead_id, &seen, call.now)?,
        db.scrapes()
            .succeed(org, id, found.len(), cost_usd, call.now)?,
        db.runs().renew(org, &scrape.run_id, call.now)?,
    ]);
    db.batch(statements).await?;
    answer_scrape(call, org, id).await
}

/// `GET /v1/orgs/<org>/leads/<lead>/activities?from=&limit=`: a page of what collection found of
/// a lead, the latest it did first.
pub async fn lead_activities(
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
    let asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .page_of_lead(org, lead, asked.from.as_deref(), asked.limit, call.now)
        .await?;
    Ok(http::json(200, &page)?)
}

// --- What the actions share -----------------------------------------------------------------

/// Where in R2 a scrape's items are: `orgs/<org>/scrapes/<scrape>.json`, one JSON object of
/// each item by its activity's [`item_key`].
pub fn bundle_key(org: &str, scrape: &str) -> String {
    format!("orgs/{org}/scrapes/{scrape}.json")
}

/// An item's key in its scrape's bundle: its kind and LinkedIn id, "post:7514314028903628801".
pub fn item_key(kind: Kind, external_id: &str) -> String {
    format!("{}:{external_id}", kind.as_str())
}

/// The org's run `id`, which the user's desktop runs: a 404 for no such run, a 403 for
/// another member's.
/// Ends `org`'s runs whose lease ran out (models/runs.rs, `end_expired`), before a route reads
/// whether one is under way: a run whose desktop went silent at 22:41 reads as ended, `partial`
/// or so, from 22:56 on, whoever asks, instead of running until the next run starts.
async fn end_expired(call: &Call<'_>, org: &str) -> Result<(), Refusal> {
    call.db
        .batch(call.db.runs().end_expired(org, call.now)?)
        .await?;
    Ok(())
}

async fn own_run(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Run, Refusal> {
    let run = call
        .db
        .runs()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    if run.started_by != entered.user {
        return Err(Refusal::new(403, "This run is another member's."));
    }
    Ok(run)
}

/// The org's scrape `id`, still running, in a run the user's desktop runs: a 404 for no such
/// scrape, a 403 for another member's run, a 409 for one that ended.
async fn running_scrape(
    call: &Call<'_>,
    entered: &Entered,
    org: &str,
    id: &str,
) -> Result<Scrape, Refusal> {
    let scrape = call
        .db
        .scrapes()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    own_run(call, entered, org, &scrape.run_id).await?;
    if scrape.status != ScrapeStatus::Running {
        return Err(Refusal::new(409, "This scrape has ended already."));
    }
    Ok(scrape)
}

async fn answer_scrape(call: &Call<'_>, org: &str, id: &str) -> Result<Response, Refusal> {
    let scrape = call
        .db
        .scrapes()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &scrape)?)
}

/// A cost in US dollars: a number, not below zero, or a 400.
fn cost(usd: f64) -> Result<f64, Refusal> {
    if !usd.is_finite() || usd < 0.0 {
        return Err(Refusal::bad_request(
            "A cost is a number of dollars, 0 or more.",
        ));
    }
    Ok(usd)
}

/// A schedule slot's form: "2026-10-22T08:00".
fn is_slot(slot: &str) -> bool {
    let bytes = slot.as_bytes();
    bytes.len() == 16
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 => *byte == b':',
            _ => byte.is_ascii_digit(),
        })
}

/// What a scrape found, each checked as the activities table takes it, and each kept once
/// (the same kind and LinkedIn id given twice, the first); a 400 for one that won't do.
///
/// | kind       | needs                       | refuses                       |
/// | ---------- | --------------------------- | ----------------------------- |
/// | `post`     |                             |                               |
/// | `comment`  | the post it was made on     | counts                        |
/// | `reaction` | the post it was made on     | text, a time, counts          |
fn checked(found: Vec<Found>) -> Result<Vec<Found>, Refusal> {
    if found.len() > MAX_ACTIVITIES {
        return Err(Refusal::bad_request(format!(
            "A scrape reports {MAX_ACTIVITIES} activities at most."
        )));
    }
    let mut kept: Vec<Found> = Vec::with_capacity(found.len());
    for found in found {
        if let Some(problem) = problem(&found) {
            return Err(Refusal::bad_request(problem));
        }
        let again = kept
            .iter()
            .any(|seen| seen.kind == found.kind && seen.external_id == found.external_id);
        if !again {
            kept.push(found);
        }
    }
    Ok(kept)
}

/// What is wrong with one activity found, if anything.
fn problem(found: &Found) -> Option<&'static str> {
    if found.external_id.trim().is_empty() || found.url.trim().is_empty() {
        return Some("An activity needs its LinkedIn id and link.");
    }
    if found.kind != Kind::Post && found.target.is_none() {
        return Some("A comment or reaction needs the post it was made on.");
    }
    if found.kind == Kind::Reaction && (found.text.is_some() || found.occurred_at.is_some()) {
        return Some("A reaction has no text and no time.");
    }
    if found.kind != Kind::Post && found.engagement.is_some() {
        return Some("Only a post has counts.");
    }
    let negative = found.engagement.as_ref().is_some_and(|counts| {
        [counts.reactions, counts.comments, counts.shares]
            .into_iter()
            .chain(counts.kinds.iter().map(|kind| kind.count))
            .any(|count| count < 0)
    });
    if negative {
        return Some("A count is 0 or more.");
    }
    None
}

/// An activity found, as stored, with `id` if it's new.
fn activity(found: &Found, id: String) -> NewActivity {
    let target = found.target.as_ref();
    NewActivity {
        id,
        kind: found.kind,
        external_id: found.external_id.clone(),
        url: found.url.clone(),
        text: found.text.clone(),
        occurred_at: found.occurred_at,
        target_url: target.map(|target| target.url.clone()),
        target_text: target.and_then(|target| target.text.clone()),
        target_author: target.and_then(|target| target.author.clone()),
        target_author_picture: target.and_then(|target| target.author_picture.clone()),
        target_author_url: target.and_then(|target| target.author_url.clone()),
        share_id: share_id(found.kind, &found.raw),
        thread_id: thread_id(found.kind, &found.raw),
        media: media::of_item(&found.raw, found.kind),
    }
}

/// A post's counts as found, by kind of reaction; none for what has none.
fn counts(found: &Found) -> Option<Counts> {
    let seen = found.engagement.as_ref()?;
    let of = |reaction: Reaction| {
        seen.kinds
            .iter()
            .filter(|kind| kind.reaction == reaction)
            .map(|kind| kind.count)
            .sum()
    };
    Some(Counts {
        external_id: found.external_id.clone(),
        reactions: seen.reactions,
        comments: seen.comments,
        shares: seen.shares,
        like: of(Reaction::Like),
        celebrate: of(Reaction::Celebrate),
        support: of(Reaction::Support),
        love: of(Reaction::Love),
        insightful: of(Reaction::Insightful),
        funny: of(Reaction::Funny),
    })
}

/// A post's share id, from its item: the number in its `shareUrn`, as the desktop reads it
/// (its models/activities.rs, `SHARE_ID`).
///
/// | kind    | `shareUrn`                             | share id                |
/// | ------- | -------------------------------------- | ----------------------- |
/// | post    | `"urn:li:ugcPost:7514314028903628801"` | `"7514314028903628801"` |
/// | post    | `"urn:li:share:7515701585461559296"`   | `"7515701585461559296"` |
/// | post    | none, or another kind of urn           | none                    |
/// | comment | anything                               | none                    |
fn share_id(kind: Kind, raw: &Value) -> Option<String> {
    if kind != Kind::Post {
        return None;
    }
    let urn = raw.get("shareUrn")?.as_str()?;
    urn.strip_prefix("urn:li:share:")
        .or_else(|| urn.strip_prefix("urn:li:ugcPost:"))
        .map(str::to_string)
}

/// The post a post's reactions and comments go to, from its item: its `engagement.id` (the
/// original's, for a repost), as text whether the item has it as a number or text.
fn thread_id(kind: Kind, raw: &Value) -> Option<String> {
    if kind != Kind::Post {
        return None;
    }
    match raw.get("engagement")?.get("id")? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

/// A detail as kept: trimmed, and none when blank.
fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn found(kind: Kind, id: &str) -> Found {
        Found {
            kind,
            external_id: id.into(),
            url: "https://www.linkedin.com/feed/update/x".into(),
            text: None,
            occurred_at: None,
            target: None,
            engagement: None,
            raw: json!({}),
        }
    }

    fn on_a_post() -> Option<TargetSeen> {
        Some(TargetSeen {
            url: "https://www.linkedin.com/feed/update/y".into(),
            text: None,
            author: None,
            author_picture: None,
            author_url: None,
        })
    }

    #[test]
    fn reads_a_slot() {
        assert!(is_slot("2026-10-22T08:00"));
        for slot in ["2026-10-22 08:00", "2026-10-22T8:00", "8am", ""] {
            assert!(!is_slot(slot), "{slot}");
        }
    }

    #[test]
    fn keeps_each_activity_found_once() {
        let kept = checked(vec![
            found(Kind::Post, "1"),
            found(Kind::Post, "1"),
            found(Kind::Post, "2"),
        ])
        .unwrap();

        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn refuses_what_the_table_would() {
        let comment = found(Kind::Comment, "1");
        let mut reaction = found(Kind::Reaction, "2");
        reaction.target = on_a_post();
        reaction.text = Some("Great!".into());
        let mut counted = found(Kind::Comment, "3");
        counted.target = on_a_post();
        counted.engagement = Some(EngagementSeen {
            reactions: 1,
            comments: 0,
            shares: 0,
            kinds: vec![],
        });

        for found in [comment, reaction, counted] {
            assert_eq!(checked(vec![found]).unwrap_err().status, 400);
        }
        let too_many = (0..=MAX_ACTIVITIES)
            .map(|n| found(Kind::Post, &n.to_string()))
            .collect();
        assert_eq!(checked(too_many).unwrap_err().status, 400);
    }

    #[test]
    fn reads_a_posts_other_ids_from_its_item() {
        let item = json!({
            "shareUrn": "urn:li:ugcPost:7514314028903628801",
            "engagement": { "id": 7511362482314268672_u64 },
        });

        assert_eq!(
            share_id(Kind::Post, &item).as_deref(),
            Some("7514314028903628801")
        );
        assert_eq!(
            thread_id(Kind::Post, &item).as_deref(),
            Some("7511362482314268672")
        );
        assert_eq!(share_id(Kind::Comment, &item), None);
        assert_eq!(
            share_id(Kind::Post, &json!({ "shareUrn": "urn:li:share:7" })).as_deref(),
            Some("7")
        );
        assert_eq!(
            share_id(Kind::Post, &json!({ "shareUrn": "urn:li:x:7" })),
            None
        );
    }

    #[test]
    fn counts_a_posts_reactions_by_kind() {
        let mut post = found(Kind::Post, "1");
        post.engagement = Some(EngagementSeen {
            reactions: 11,
            comments: 2,
            shares: 1,
            kinds: vec![
                KindSeen {
                    reaction: Reaction::Love,
                    count: 8,
                },
                KindSeen {
                    reaction: Reaction::Like,
                    count: 3,
                },
            ],
        });

        let counts = counts(&post).unwrap();

        assert_eq!(
            (counts.reactions, counts.love, counts.like, counts.funny),
            (11, 8, 3, 0)
        );
        assert!(super::counts(&found(Kind::Post, "2")).is_none());
    }
}
