//! The org's issue labels (routes.rs): its names for kinds of issues, apart from the leads'
//! tags (src/tags.rs) and the content tags (src/content/tags.rs).
//!
//! ```text
//! GET    /v1/orgs/<org>/issue-labels         { "labels": [{ "id", "name": "Bug", "createdAt" }] }
//! POST   /v1/orgs/<org>/issue-labels         { "name": "Bug" }   → 201 the label
//! PUT    /v1/orgs/<org>/issue-labels/<id>    { "name": "Bugs" }
//! DELETE /v1/orgs/<org>/issue-labels/<id>    taken off every issue too
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use crate::Call;
use crate::content::name_problem;
use crate::http::{self, Refusal, sentence};
use crate::models::issues::labels::IssueLabel;
use crate::{orgs, random};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Serialize)]
struct Labels {
    labels: Vec<IssueLabel>,
}

/// `GET /v1/orgs/<org>/issue-labels`: the org's labels, by name.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let labels = call.db.issue_labels().list(org).await?;
    Ok(http::json(200, &Labels { labels })?)
}

/// `POST /v1/orgs/<org>/issue-labels`: adds a label; a 400 for a name that isn't 1 to 40
/// characters, a 409 when one is named so already, whatever its case.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Name = http::body(request).await?;
    named(&body.name)?;
    let id = random::id()?;
    let label = call
        .db
        .issue_labels()
        .add(org, &id, &body.name, call.now)
        .await?
        .ok_or_else(|| taken(&body.name))?;
    Ok(http::json(201, &label)?)
}

/// `PUT /v1/orgs/<org>/issue-labels/<id>`: renames a label; a 404 for no such label, a 409 when
/// another is named so already.
pub async fn rename(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Name = http::body(request).await?;
    named(&body.name)?;
    let labels = call.db.issue_labels();
    if let Some(label) = labels.rename(org, id, &body.name, call.now).await? {
        return Ok(http::json(200, &label)?);
    }
    if !labels.exists(org, id).await? {
        return Err(Refusal::not_found());
    }
    Err(taken(&body.name))
}

/// `DELETE /v1/orgs/<org>/issue-labels/<id>`: removes a label, and takes it off every issue.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.issue_labels().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// Refuses (400) a name that isn't 1 to 40 characters, trimmed.
fn named(name: &str) -> Result<(), Refusal> {
    match name_problem(name, "label") {
        Some(problem) => Err(Refusal::bad_request(sentence(&problem))),
        None => Ok(()),
    }
}

/// The 409 for a name another label has.
fn taken(name: &str) -> Refusal {
    Refusal::new(
        409,
        format!("A label named \"{}\" exists already.", name.trim()),
    )
}
