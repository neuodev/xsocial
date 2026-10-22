//! An org's tags (routes.rs): listing, adding, changing, ranking and removing them. Any member
//! may, as the tags are the org's (docs/cloud.md, §2). Every route enters the org first
//! (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```json
//! POST /v1/orgs/<org>/tags           { "name": "Job post", "description": "A job they share." }
//! 201                                { "id": "…", "name": "Job post", "description": "…",
//!                                      "priority": null, "createdAt": 1791000000000 }
//! PUT  /v1/orgs/<org>/tags/priority  { "ids": ["<funding>", "<job post>"] }
//! 200                                { "tags": [ … every tag, as ranked now … ] }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::tags::check;

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::tags::{Tag, ranking_problem};
use crate::{orgs, random};

/// `POST /v1/orgs/<org>/tags` and `PUT /v1/orgs/<org>/tags/<id>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagText {
    name: String,
    description: String,
}

/// `PUT /v1/orgs/<org>/tags/priority`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ranking {
    /// The tags ranked, the highest first; every other is unranked.
    ids: Vec<String>,
}

#[derive(Serialize)]
struct TagList {
    tags: Vec<Tag>,
}

/// `GET /v1/orgs/<org>/tags`: the tags, in the order they were added.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let tags = call.db.tags().list(org).await?;
    Ok(http::json(200, &TagList { tags })?)
}

/// `POST /v1/orgs/<org>/tags`: adds a tag; a 409 when one is named so already.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: TagText = http::body(request).await?;
    checked(&body)?;

    let id = random::id()?;
    let tag = call
        .db
        .tags()
        .add(org, &id, &body.name, &body.description, call.now)
        .await?
        .ok_or_else(|| taken(&body.name))?;
    Ok(http::json(201, &tag)?)
}

/// `PUT /v1/orgs/<org>/tags/<id>`: renames and redescribes a tag; a 404 for no such tag, a 409
/// when another is named so already.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: TagText = http::body(request).await?;
    checked(&body)?;

    let tags = call.db.tags();
    if let Some(tag) = tags
        .update(org, id, &body.name, &body.description, call.now)
        .await?
    {
        return Ok(http::json(200, &tag)?);
    }
    // Nothing changed: no such tag, or the name is another's.
    let exists = tags.list(org).await?.iter().any(|tag| tag.id == id);
    Err(if exists {
        taken(&body.name)
    } else {
        Refusal::not_found()
    })
}

/// `PUT /v1/orgs/<org>/tags/priority`: ranks the tags in the order given, every other unranked;
/// answers every tag as it stands. A 400 for an id not of the org's tags, or given twice.
pub async fn rank(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Ranking = http::body(request).await?;

    let tags = call.db.tags();
    if let Some(problem) = ranking_problem(&tags.list(org).await?, &body.ids) {
        return Err(Refusal::bad_request(problem));
    }
    tags.prioritize(org, &body.ids, call.now).await?;
    let tags = tags.list(org).await?;
    Ok(http::json(200, &TagList { tags })?)
}

/// `DELETE /v1/orgs/<org>/tags/<id>`: removes a tag; a 404 for no such tag.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.tags().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// A 400 saying why, when the tag's name or description won't do (packages/core, tags::check).
fn checked(body: &TagText) -> Result<(), Refusal> {
    match check(&body.name, &body.description) {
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

/// The core's lower-case reason as a sentence for the user: "a tag needs a name" → "A tag needs
/// a name."
fn sentence(problem: &str) -> String {
    let mut characters = problem.chars();
    let first = characters.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), characters.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_as_a_sentence() {
        assert_eq!(sentence("a tag needs a name"), "A tag needs a name.");
        assert_eq!(sentence(""), ".");
    }
}
