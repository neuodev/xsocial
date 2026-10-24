//! The org's content tags (routes.rs): names for its ideas, and later its refs, assets and
//! publications, apart from the activity tags (src/tags.rs).
//!
//! ```text
//! GET    /v1/orgs/<org>/content-tags         { "tags": [{ "id", "name": "Hiring", "createdAt" }] }
//! POST   /v1/orgs/<org>/content-tags         { "name": "Hiring" }   → 201 the tag
//! PUT    /v1/orgs/<org>/content-tags/<id>    { "name": "Hiring now" }
//! DELETE /v1/orgs/<org>/content-tags/<id>    taken off every idea too
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use super::name_problem;
use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::content::tags::ContentTag;
use crate::{orgs, random};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Serialize)]
struct Tags {
    tags: Vec<ContentTag>,
}

/// `GET /v1/orgs/<org>/content-tags`: the org's content tags, by name.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let tags = call.db.content_tags().list(org).await?;
    Ok(http::json(200, &Tags { tags })?)
}

/// `POST /v1/orgs/<org>/content-tags`: adds a tag; a 400 for a name that isn't 1 to 40
/// characters, a 409 when one is named so already, whatever its case.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Name = http::body(request).await?;
    named(&body.name)?;
    let id = random::id()?;
    let tag = call
        .db
        .content_tags()
        .add(org, &id, &body.name, call.now)
        .await?
        .ok_or_else(|| taken(&body.name))?;
    Ok(http::json(201, &tag)?)
}

/// `PUT /v1/orgs/<org>/content-tags/<id>`: renames a tag; a 404 for no such tag, a 409 when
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
    let tags = call.db.content_tags();
    if let Some(tag) = tags.rename(org, id, &body.name, call.now).await? {
        return Ok(http::json(200, &tag)?);
    }
    if !tags.exists(org, id).await? {
        return Err(Refusal::not_found());
    }
    Err(taken(&body.name))
}

/// `DELETE /v1/orgs/<org>/content-tags/<id>`: removes a tag, and takes it off every idea.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.content_tags().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

fn named(name: &str) -> Result<(), Refusal> {
    match name_problem(name, "tag") {
        Some(problem) => Err(Refusal::bad_request(sentence(&problem))),
        None => Ok(()),
    }
}

fn taken(name: &str) -> Refusal {
    Refusal::new(
        409,
        format!("A tag named \"{}\" exists already.", name.trim()),
    )
}
