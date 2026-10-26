//! The comments on the org's ideas (routes.rs), as an issue's are (issues/comments.rs): each
//! idea's threads, oldest first, a comment opening each and the replies to it following, one level
//! deep. Any member writes one; only its writer edits it; its writer or an admin removes it, a
//! thread's opener taking its replies. The rules both share: xsocial_core::comments.
//!
//! ```text
//! GET    /v1/orgs/<org>/ideas/<id>/comments?from=&limit=   a page of threads
//! POST   /v1/orgs/<org>/ideas/<id>/comments   { "body": "Lead with the number." }   → 201
//!                                  { "body": "Agreed", "replyTo": "<comment>" }   → 201
//! PUT    /v1/orgs/<org>/idea-comments/<id>    { "body": "Lead with the number, then why." }
//! DELETE /v1/orgs/<org>/idea-comments/<id>
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::comments::{Replied, body_of, reply_problem};
use xsocial_core::ideas::Idea;

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::content::comments::{IdeaComment, NewComment};
use crate::models::members::Role;
use crate::{orgs, random};

/// A comment's text, edited.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    body: String,
}

/// A comment written: its text, and the comment it replies to, if it does.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct New {
    body: String,
    #[serde(default)]
    reply_to: Option<String>,
}

/// `GET /v1/orgs/<org>/ideas/<id>/comments`: a page of the idea's threads, oldest first. A 404
/// for no such idea.
pub async fn list(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let idea = found(call, org, id).await?;
    let asked = http::page(request)?;
    let page = call
        .db
        .idea_comments()
        .page(org, &idea.id, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `POST /v1/orgs/<org>/ideas/<id>/comments`: writes a comment on the idea, as the member,
/// opening a thread, or in reply to one opening a thread on it (`replyTo`). A 404 for no such
/// idea, or no such comment to reply to; a 400 for a text that isn't 1 to 10,000 characters, or a
/// reply to a reply or to another idea's comment.
pub async fn add(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: New = http::body(request).await?;
    let body = body_of(&written.body).map_err(refused)?;
    let idea = found(call, org, id).await?;

    // The comment replied to, when it is a reply: one of the org's, opening a thread on this
    // idea.
    if let Some(parent) = &written.reply_to {
        let parent = existing(call, org, parent).await?;
        let replied = Replied {
            subject: &parent.idea_id,
            parent_id: parent.parent_id.as_deref(),
        };
        if let Some(problem) = reply_problem(&replied, &idea.id) {
            return Err(Refusal::new(400, problem));
        }
    }

    let comment_id = random::id()?;
    let comment = NewComment {
        idea: &idea.id,
        reply_to: written.reply_to.as_deref(),
        member: &entered.user,
        body,
    };
    let added = call
        .db
        .idea_comments()
        .add(org, &comment_id, &comment, call.now)
        .await?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/idea-comments/<id>`: puts a new text in place of a comment's; its writer
/// only (a 403 for anyone else). A 404 for no such comment; a 400 as for writing one.
pub async fn edit(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: Written = http::body(request).await?;
    let body = body_of(&written.body).map_err(refused)?;
    let comment = existing(call, org, id).await?;
    if comment.created_by != entered.user {
        return Err(Refusal::new(403, "Only its writer edits a comment."));
    }
    let edited = call
        .db
        .idea_comments()
        .edit(org, id, body, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &edited)?)
}

/// `DELETE /v1/orgs/<org>/idea-comments/<id>`: removes a comment, a thread's opener taking its
/// replies; its writer or an admin (a 403 for any other member). A 404 for no such comment.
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
    if !call.db.idea_comments().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `org`'s idea `id`; a 404 when it has none.
async fn found(call: &Call<'_>, org: &str, id: &str) -> Result<Idea, Refusal> {
    call.db
        .ideas()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// `org`'s comment `id`; a 404 when it has none.
async fn existing(call: &Call<'_>, org: &str, id: &str) -> Result<IdeaComment, Refusal> {
    call.db
        .idea_comments()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// A comment's text refused: a 400 saying why, as a sentence.
fn refused(problem: String) -> Refusal {
    Refusal::bad_request(sentence(&problem))
}
