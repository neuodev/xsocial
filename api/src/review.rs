//! The review (routes.rs): each member's list of what their leads did that Claude wrote a
//! proposal for, to engage with on LinkedIn and settle, or snooze for later; the org's feed of
//! everything collected; and the member's proposals still being written, or that failed. Every
//! route enters the org first (orgs.rs, `enter`): a 404 for anyone outside it. Any member reads
//! the feed and any activity; only a lead's owner settles, snoozes or wakes its activities, which
//! are in their review alone.
//!
//! ```text
//! GET  /v1/orgs/<org>/review?shelf=waiting&importance=high&from=&limit=
//! GET  /v1/orgs/<org>/review/counts?shelf=snoozed        { "high": 2, "medium": 5, "low": 1 }
//! POST /v1/orgs/<org>/activities/<id>/snooze             { "until": 1792000000000 }
//! POST /v1/orgs/<org>/activities/<id>/settle
//! GET  /v1/orgs/<org>/feed?kind=post&leads=<id>,<id>&importance=&from=&limit=
//! GET  /v1/orgs/<org>/proposals?status=failed&from=&limit=
//! ```

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::activities::{Importance, Kind};
use xsocial_core::proposals::Status;

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::activities::{Activity, FeedAsked, Shelf};
use crate::models::proposals::Proposal;
use crate::orgs::{self, Entered};

/// The most leads a feed is narrowed to at once.
const MAX_LEADS: usize = 100;

/// `POST /v1/orgs/<org>/activities/<id>/snooze`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snooze {
    /// Until when, in milliseconds: a moment to come.
    until: i64,
}

#[derive(Serialize)]
struct Count {
    count: i64,
}

/// `GET /v1/orgs/<org>/review?shelf=&importance=&from=&limit=`: a page of the user's review, the
/// unsettled activities of the leads they own whose proposal Claude wrote, the most important
/// first, then newest first. `shelf` is `waiting` (the default) or `snoozed`; `importance` keeps
/// one level, the unranked ones with medium.
pub async fn review(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let shelf = shelf(request)?;
    let importance: Option<Importance> = http::query_as(request, "importance")?;
    let asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .review(
            org,
            &entered.user,
            shelf,
            importance,
            asked.from.as_deref(),
            asked.limit,
            call.now,
        )
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/review/counts?shelf=`: how many activities of the user's review are on
/// the shelf, at each level of importance.
pub async fn review_counts(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let shelf = shelf(request)?;
    let counts = call
        .db
        .activities()
        .review_counts(org, &entered.user, shelf, call.now)
        .await?;
    Ok(http::json(200, &counts)?)
}

/// `GET /v1/orgs/<org>/feed?kind=&leads=&importance=&from=&limit=`: a page of everything
/// collected of the org's leads still on the list, the newest found first, narrowed to a kind,
/// some leads (their ids, comma-separated) and a level of importance.
pub async fn feed(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let leads = leads(request)?;
    let asked = FeedAsked {
        kind: http::query_as::<Kind>(request, "kind")?,
        leads: leads.as_deref(),
        importance: http::query_as::<Importance>(request, "importance")?,
    };
    let page_asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .feed(
            org,
            &asked,
            page_asked.from.as_deref(),
            page_asked.limit,
            call.now,
        )
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/feed/counts?kind=&leads=`: how many activities the feed holds at each
/// level of importance, for a kind and some leads: the counts of its sub-tabs.
pub async fn feed_counts(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let leads = leads(request)?;
    let asked = FeedAsked {
        kind: http::query_as::<Kind>(request, "kind")?,
        leads: leads.as_deref(),
        importance: None,
    };
    let counts = call.db.activities().feed_counts(org, &asked).await?;
    Ok(http::json(200, &counts)?)
}

/// `GET /v1/orgs/<org>/activities/<id>`: one activity, whoever's lead did it.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let activity = find(call, org, id).await?;
    Ok(http::json(200, &activity)?)
}

/// `POST /v1/orgs/<org>/activities/<id>/settle`: the lead's owner engaged with the activity, or
/// chose not to, and it leaves their review. A 409 for one settled already, which keeps its time.
pub async fn settle(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().settle(org, id, call.now).await? {
        return Err(Refusal::new(409, "This activity is settled already."));
    }
    respond(call, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/snooze`: out of the lead's owner's review until a moment
/// to come, and back after on its own; again on one snoozed moves it. A 400 for a moment past, a
/// 409 for one settled, no longer in the review to snooze.
pub async fn snooze(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Snooze = http::body(request).await?;
    own(call, &entered, org, id).await?;
    if body.until <= call.now {
        return Err(Refusal::bad_request("Snooze it until a moment to come."));
    }
    if !call.db.activities().snooze(org, id, body.until).await? {
        return Err(Refusal::new(409, "A settled activity can't be snoozed."));
    }
    respond(call, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/wake`: a snoozed activity back in its lead's owner's
/// review now. A 409 for one not snoozed.
pub async fn wake(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().wake(org, id).await? {
        return Err(Refusal::new(409, "This activity isn't snoozed."));
    }
    respond(call, org, id).await
}

/// `GET /v1/orgs/<org>/proposals?status=&from=&limit=`: a page of the proposals in one status
/// (`writing`, the default, `written` or `failed`) on the leads the user owns, the oldest first,
/// with the activities they answer (each once, in no order). A failed one whose activity was
/// settled is left out.
pub async fn proposals(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let status = status(request)?;
    let asked = http::page(request)?;
    let page = call
        .db
        .proposals()
        .page(
            org,
            &entered.user,
            status,
            asked.from.as_deref(),
            asked.limit,
        )
        .await?;
    let ids: BTreeSet<&str> = page
        .proposals
        .iter()
        .map(|proposal| proposal.activity_id.as_str())
        .collect();
    let ids = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("a page's activities: {error}")))?;
    let activities = call.db.activities().among(org, &ids, call.now).await?;
    let page = ProposalPage {
        proposals: page.proposals,
        activities,
        next: page.next,
    };
    Ok(http::json(200, &page)?)
}

/// A page of proposals, with the activities they answer, and where the next page starts.
#[derive(Serialize)]
struct ProposalPage {
    proposals: Vec<Proposal>,
    activities: Vec<Activity>,
    next: Option<String>,
}

/// `GET /v1/orgs/<org>/proposals/count?status=`: how many of the user's proposals are in one
/// status, as [`proposals`] lists them: `{ "count": 2 }`.
pub async fn proposal_count(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let status = status(request)?;
    let count = call
        .db
        .proposals()
        .count(org, &entered.user, status)
        .await?;
    Ok(http::json(200, &Count { count })?)
}

// --- What the actions share -----------------------------------------------------------------

/// The `?shelf=` asked for: `waiting` when none is.
fn shelf(request: &Request) -> Result<Shelf, Refusal> {
    Ok(http::query_as(request, "shelf")?.unwrap_or(Shelf::Waiting))
}

/// The `?status=` asked for: `writing` when none is.
fn status(request: &Request) -> Result<Status, Refusal> {
    Ok(http::query_as(request, "status")?.unwrap_or(Status::Writing))
}

/// The `?leads=` asked for, comma-separated ids, as the JSON array the feed's query reads:
/// `a,b` → `["a","b"]`; `None` when none is, for every lead. A 400 for more than 100.
fn leads(request: &Request) -> Result<Option<String>, Refusal> {
    let Some(leads) = http::query(request, "leads")? else {
        return Ok(None);
    };
    let ids: Vec<&str> = leads
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    if ids.len() > MAX_LEADS {
        return Err(Refusal::bad_request(format!(
            "A feed takes at most {MAX_LEADS} leads."
        )));
    }
    if ids.is_empty() {
        return Ok(None);
    }
    let json = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("a feed's leads: {error}")))?;
    Ok(Some(json))
}

/// The org's activity `id`, or a 404.
async fn find(call: &Call<'_>, org: &str, id: &str) -> Result<Activity, Refusal> {
    call.db
        .activities()
        .get(org, id, call.now)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The org's activity `id`, of a lead the user owns: a 404 for no such activity, a 403 for
/// another member's.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Activity, Refusal> {
    let activity = find(call, org, id).await?;
    if activity.owner_id != entered.user {
        return Err(Refusal::new(403, "This activity is another member's."));
    }
    Ok(activity)
}

async fn respond(call: &Call<'_>, org: &str, id: &str) -> Result<Response, Refusal> {
    let activity = find(call, org, id).await?;
    Ok(http::json(200, &activity)?)
}
