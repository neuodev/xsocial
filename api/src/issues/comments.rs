//! The comments on the org's issues (routes.rs): each issue's thread, oldest first. Any member
//! writes one; only its writer edits it; its writer or an admin removes it.
//!
//! ```text
//! GET    /v1/orgs/<org>/issues/<id or number>/comments?from=&limit=   a page, oldest first
//! POST   /v1/orgs/<org>/issues/<id or number>/comments   { "body": "Looks good" }   → 201
//! PUT    /v1/orgs/<org>/issue-comments/<id>              { "body": "Looks good, ship it" }
//! DELETE /v1/orgs/<org>/issue-comments/<id>
//! ```

use serde::Deserialize;
use worker::{Request, Response};

use super::issue::{found, refused};
use super::rules::comment_of;
use crate::Call;
use crate::http::{self, Refusal};
use crate::models::issues::comments::IssueComment;
use crate::models::members::Role;
use crate::{orgs, random};

/// A comment's text, written or edited.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    body: String,
}

/// `GET /v1/orgs/<org>/issues/<id or number>/comments`: a page of the issue's thread, oldest
/// first. A 404 for no such issue.
pub async fn list(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    let asked = http::page(request)?;
    let page = call
        .db
        .issue_comments()
        .page(org, &issue.id, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `POST /v1/orgs/<org>/issues/<id or number>/comments`: writes a comment on the issue, as the
/// member. A 404 for no such issue; a 400 for a text that isn't 1 to 10,000 characters.
pub async fn add(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: Written = http::body(request).await?;
    let body = comment_of(&written.body).map_err(refused)?;
    let issue = found(call, org, key).await?;
    let id = random::id()?;
    let comment = call
        .db
        .issue_comments()
        .add(org, &id, &issue.id, &entered.user, body, call.now)
        .await?;
    Ok(http::json(201, &comment)?)
}

/// `PUT /v1/orgs/<org>/issue-comments/<id>`: puts a new text in place of a comment's; its writer
/// only (a 403 for anyone else). A 404 for no such comment; a 400 as for writing one.
pub async fn edit(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: Written = http::body(request).await?;
    let body = comment_of(&written.body).map_err(refused)?;
    let comment = existing(call, org, id).await?;
    if comment.created_by != entered.user {
        return Err(Refusal::new(403, "Only its writer edits a comment."));
    }
    let edited = call
        .db
        .issue_comments()
        .edit(org, id, body, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &edited)?)
}

/// `DELETE /v1/orgs/<org>/issue-comments/<id>`: removes a comment; its writer or an admin (a 403
/// for any other member). A 404 for no such comment.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let comment = existing(call, org, id).await?;
    if comment.created_by != entered.user && entered.role != Role::Admin {
        return Err(Refusal::new(
            403,
            "Only its writer or an admin removes a comment.",
        ));
    }
    if !call.db.issue_comments().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `org`'s comment `id`; a 404 when it has none.
async fn existing(call: &Call<'_>, org: &str, id: &str) -> Result<IssueComment, Refusal> {
    call.db
        .issue_comments()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}
