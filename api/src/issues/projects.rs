//! The org's projects (routes.rs): larger outcomes its issues may belong to, Linear's, each with
//! a lead, a status, dates and how far its issues are. Any member makes and changes them.
//!
//! ```text
//! GET    /v1/orgs/<org>/projects?status=&from=&limit=   a page, by status then name
//! POST   /v1/orgs/<org>/projects        { "name": "Hiring series", "summary": "Five posts",
//!                                         "description": "## Why…", "status": "planned",
//!                                         "priority": "high", "leadId": "<user>",
//!                                         "startOn": "2026-11-02", "targetOn": "2026-12-18" } → 201
//! GET    /v1/orgs/<org>/projects/<id>
//! PUT    /v1/orgs/<org>/projects/<id>   any of POST's fields; what it leaves out stays, and null
//!                                       takes off a summary, a description, a lead or a day
//! DELETE /v1/orgs/<org>/projects/<id>   its issues stay, belonging to none
//! ```
//!
//! A project is made planned, with no priority, unless given others.

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::issues::priority::Priority;

use super::issue::{assignable, dated, refused};
use super::rules::{
    dates_problem, description_of, project_name_of, project_statuses_of, summary_of,
};
use crate::Call;
use crate::http::{self, Refusal};
use crate::models::issues::projects::{Change, NewProject, Project, ProjectStatus};
use crate::{orgs, random};

/// `POST /v1/orgs/<org>/projects`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Added {
    name: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    description: Option<String>,
    /// Planned when not given.
    #[serde(default)]
    status: Option<ProjectStatus>,
    /// None when not given.
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default)]
    lead_id: Option<String>,
    #[serde(default)]
    start_on: Option<String>,
    #[serde(default)]
    target_on: Option<String>,
}

/// `PUT /v1/orgs/<org>/projects/<id>`: what it gives changes, what it leaves out stays; `null`
/// takes off what may be none.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Changed {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "http::change")]
    summary: http::Change<String>,
    #[serde(default, deserialize_with = "http::change")]
    description: http::Change<String>,
    #[serde(default)]
    status: Option<ProjectStatus>,
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default, deserialize_with = "http::change")]
    lead_id: http::Change<String>,
    #[serde(default, deserialize_with = "http::change")]
    start_on: http::Change<String>,
    #[serde(default, deserialize_with = "http::change")]
    target_on: http::Change<String>,
}

/// `GET /v1/orgs/<org>/projects`: a page of the org's projects, by status (backlog first,
/// canceled last) then name, kept to the statuses asked for. A 400 for a status that isn't one.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let status = http::query(request, "status")?;
    let statuses = project_statuses_of(status.as_deref()).map_err(refused)?;
    let asked = http::page(request)?;
    let page = call
        .db
        .projects()
        .page(org, &statuses, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/projects/<id>`: one project.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let project = found(call, org, id).await?;
    Ok(http::json(200, &project)?)
}

/// `POST /v1/orgs/<org>/projects`: adds a project, made by the member. A 400 for a name that isn't
/// one line of 1 to 80 characters, a summary that isn't one of at most 255, a description over
/// 20,000, a lead who isn't a member, a day that isn't one or an end before the start; a 409 for a
/// name another project has, whatever its case.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Added = http::body(request).await?;

    // What it says, checked: blank texts are none.
    let name = project_name_of(&body.name).map_err(refused)?;
    let summary = optional_text(body.summary.as_deref(), summary_of)?;
    let description = optional_text(body.description.as_deref(), description_of)?;
    if let Some(lead) = body.lead_id.as_deref() {
        assignable(call, org, lead).await?;
    }
    in_order(body.start_on.as_deref(), body.target_on.as_deref())?;
    if call.db.projects().named(org, name, None).await? {
        return Err(taken(name));
    }

    let id = random::id()?;
    let project = NewProject {
        id: &id,
        member: &entered.user,
        name,
        summary,
        description,
        status: body.status.unwrap_or(ProjectStatus::Planned),
        priority: body.priority.unwrap_or(Priority::None),
        lead: body.lead_id.as_deref(),
        start_on: body.start_on.as_deref(),
        target_on: body.target_on.as_deref(),
    };
    let added = call
        .db
        .projects()
        .add(org, &project, call.now)
        .await?
        .ok_or_else(|| taken(name))?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/projects/<id>`: changes what it gives of a project. A 404 for no such
/// project; a 400 or 409 as for adding one, the dates checked as they will stand.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Changed = http::body(request).await?;
    let project = found(call, org, id).await?;

    // What it says, checked: blank texts, like null, take them off.
    let name = body
        .name
        .as_deref()
        .map(project_name_of)
        .transpose()
        .map_err(refused)?;
    let summary = cleared_text(&body.summary, summary_of)?;
    let description = cleared_text(&body.description, description_of)?;
    let lead = body.lead_id.as_ref().map(|lead| lead.as_deref());
    if let Some(Some(member)) = lead {
        assignable(call, org, member).await?;
    }
    if let Some(name) = name
        && call.db.projects().named(org, name, Some(id)).await?
    {
        return Err(taken(name));
    }

    // The dates as they will stand, each given or as it is: an end moved before the start, or a
    // start after the end, is refused.
    let start_on = body.start_on.as_ref().map(|day| day.as_deref());
    let target_on = body.target_on.as_ref().map(|day| day.as_deref());
    let start = start_on.unwrap_or(project.start_on.as_deref());
    let target = target_on.unwrap_or(project.target_on.as_deref());
    in_order(start, target)?;

    let change = Change {
        name,
        summary,
        description,
        status: body.status,
        priority: body.priority,
        lead,
        start_on,
        target_on,
    };
    let updated = call
        .db
        .projects()
        .update(org, id, &change, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &updated)?)
}

/// `DELETE /v1/orgs/<org>/projects/<id>`: removes a project; its issues stay, belonging to none.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.projects().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `org`'s project `id`; a 404 when it has none.
async fn found(call: &Call<'_>, org: &str, id: &str) -> Result<Project, Refusal> {
    call.db
        .projects()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// A text given to a new project, read by `rule` (none for a blank one); none when not given.
fn optional_text<'a>(
    text: Option<&'a str>,
    rule: fn(&'a str) -> Result<Option<&'a str>, String>,
) -> Result<Option<&'a str>, Refusal> {
    match text {
        Some(text) => rule(text).map_err(refused),
        None => Ok(None),
    }
}

/// A text a change gives, read by `rule`: left out, it stays (`None`); null or blank, it is taken
/// off (`Some(None)`); else the text.
fn cleared_text<'a>(
    text: &'a http::Change<String>,
    rule: fn(&'a str) -> Result<Option<&'a str>, String>,
) -> Result<Option<Option<&'a str>>, Refusal> {
    match text {
        None => Ok(None),
        Some(None) => Ok(Some(None)),
        Some(Some(text)) => rule(text).map(Some).map_err(refused),
    }
}

/// Refuses (400) a day that isn't one, or an end before the start.
fn in_order(start: Option<&str>, target: Option<&str>) -> Result<(), Refusal> {
    for day in [start, target].into_iter().flatten() {
        dated(day)?;
    }
    match dates_problem(start, target) {
        Some(problem) => Err(refused(problem)),
        None => Ok(()),
    }
}

/// The 409 for a name another project has.
fn taken(name: &str) -> Refusal {
    Refusal::new(409, format!("A project named \"{name}\" exists already."))
}
