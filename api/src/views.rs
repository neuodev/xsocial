//! Profile views (routes.rs): the org's leads who viewed a member's own LinkedIn profile, as the
//! Chrome extension reads LinkedIn's "Who's viewed your profile" page. Every route enters the org
//! first (orgs.rs, `enter`): a 404 for anyone outside it. Each member's views are their own.
//!
//! ```text
//! POST /v1/orgs/<org>/profile-views           { "viewers": [{ "profile": "…", "viewedAt": …, "precision": 86400000 }] }
//! POST /v1/orgs/<org>/profile-views/viewers   { "profiles": ["linkedin.com/in/jane-doe", …] }
//! GET  /v1/orgs/<org>/profile-views?since=1791000000000
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::leads::canonical_url;

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::leads::Lead;
use crate::models::views::{ProfileView, Viewed};
use crate::orgs;
use crate::random;

/// The most viewers or profiles a request takes: more than a page shows.
const MAX_VIEWERS: usize = 100;

/// `POST /v1/orgs/<org>/profile-views`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewers {
    viewers: Vec<Viewer>,
}

/// One viewer of the user's profile, as the page shows them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Viewer {
    /// Their LinkedIn profile, in any form a lead's is found by.
    profile: String,
    /// What they do, as the page shows it.
    #[serde(default)]
    headline: Option<String>,
    /// About when they viewed it, in milliseconds.
    viewed_at: i64,
    /// The unit LinkedIn rounded the time to, in milliseconds: 60000 for "48m".
    precision: i64,
}

/// `POST /v1/orgs/<org>/profile-views/viewers`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profiles {
    profiles: Vec<String>,
}

/// A lead who viewed the user's profile, with their views of it, the latest first.
#[derive(Serialize)]
struct LeadViews {
    lead: Lead,
    views: Vec<ProfileView>,
}

#[derive(Serialize)]
struct Leads {
    leads: Vec<LeadViews>,
}

/// `POST /v1/orgs/<org>/profile-views`: records the views of the user's profile the page shows by
/// the org's leads among the viewers; anyone else is passed over. A view read again on a later
/// visit is the same view. Answers the leads whose views changed, with all their views, in the
/// page's order, once each: none when the page shows nothing new. A 400 for a time not rounded
/// to a positive unit.
pub async fn record(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Viewers = http::body(request).await?;
    if body.viewers.len() > MAX_VIEWERS {
        return Err(Refusal::bad_request(format!(
            "A page shows at most {MAX_VIEWERS} viewers."
        )));
    }
    if let Some(viewer) = body.viewers.iter().find(|viewer| viewer.precision <= 0) {
        return Err(Refusal::bad_request(format!(
            "The view by {} has no precision: give the unit its time is rounded to.",
            viewer.profile
        )));
    }
    let mut changed: Vec<Lead> = Vec::new();
    for viewer in &body.viewers {
        let Some(lead) = find(call, org, &viewer.profile).await? else {
            continue;
        };
        let id = random::id()?;
        let headline = viewer
            .headline
            .as_deref()
            .map(str::trim)
            .filter(|headline| !headline.is_empty());
        let viewed = Viewed {
            id: &id,
            member: &entered.user,
            lead: &lead.id,
            viewed_at: viewer.viewed_at,
            precision: viewer.precision,
            headline,
        };
        let statements = Vec::from(call.db.views().record(org, &viewed, call.now)?);
        let results = call.db.batch_results(statements).await?;
        let mut touched = 0;
        for result in &results {
            touched += crate::models::changes(result)?;
        }
        if touched > 0 && !changed.iter().any(|known| known.id == lead.id) {
            changed.push(lead);
        }
    }
    // No lead's views changed: the page was seen as it was, and the org's desktops aren't told.
    let nothing = changed.is_empty();
    let answer = respond(call, org, &entered.user, changed).await?;
    http::unchanged_if(nothing, answer)
}

/// `POST /v1/orgs/<org>/profile-views/viewers`: the org's leads among `profiles` (in any form a
/// lead's is found by), in their order, once each, with their views of the user's profile: what
/// the extension's panel shows beside the page. A profile no lead's is passed over.
pub async fn viewers(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Profiles = http::body(request).await?;
    if body.profiles.len() > MAX_VIEWERS {
        return Err(Refusal::bad_request(format!(
            "A page shows at most {MAX_VIEWERS} viewers."
        )));
    }
    let mut leads: Vec<Lead> = Vec::new();
    for profile in &body.profiles {
        if let Some(lead) = find(call, org, profile).await?
            && !leads.iter().any(|known| known.id == lead.id)
        {
            leads.push(lead);
        }
    }
    respond(call, org, &entered.user, leads).await
}

/// `GET /v1/orgs/<org>/profile-views?since=`: the leads who viewed the user's profile since a
/// moment (milliseconds; every view without one), the latest viewer first, each with all their
/// views. A lead removed since is left out.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let since = match http::query(request, "since")? {
        None => 0,
        Some(since) => since
            .parse::<i64>()
            .map_err(|_| Refusal::bad_request("`since` is a moment in milliseconds."))?,
    };
    let views = call.db.views().since(org, &entered.user, since).await?;
    let mut ids: Vec<String> = Vec::new();
    for view in views {
        if !ids.contains(&view.lead_id) {
            ids.push(view.lead_id);
        }
    }
    // In the order of their latest views; `since` leaves out the leads removed.
    let leads = call.db.leads().all_of(org, &ids).await?;
    respond(call, org, &entered.user, leads).await
}

/// The org's lead on the list whose profile `profile` is, in any form a lead's is found by.
async fn find(call: &Call<'_>, org: &str, profile: &str) -> Result<Option<Lead>, Refusal> {
    let Some(url) = canonical_url(profile) else {
        return Ok(None);
    };
    Ok(call.db.leads().find(org, &url).await?)
}

/// `leads`, each with the user's views by them, as a route answers them.
async fn respond(
    call: &Call<'_>,
    org: &str,
    member: &str,
    leads: Vec<Lead>,
) -> Result<Response, Refusal> {
    let ids: Vec<&str> = leads.iter().map(|lead| lead.id.as_str()).collect();
    let mut views = call.db.views().of_leads(org, member, &ids).await?;
    let leads = leads
        .into_iter()
        .map(|lead| {
            let (theirs, rest) = views.drain(..).partition(|view| view.lead_id == lead.id);
            views = rest;
            LeadViews {
                lead,
                views: theirs,
            }
        })
        .collect();
    Ok(http::json(200, &Leads { leads })?)
}
