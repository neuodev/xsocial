//! Annotations on a pull request's lines (docs/pulls.md, §6.5; xsocial_core::annotations): any
//! member highlights lines of a changed file, with a comment or without; only its maker edits its
//! comment; any member resolves it, opens it again, or replies under it; its maker or an admin
//! removes it, its replies going with it. Each reply is edited by its writer only, removed by its
//! writer or an admin. They stay in Xsocial, never posted to GitHub.
//!
//! ```text
//! GET    /v1/orgs/<org>/repositories/<id>/pulls/<number>/annotations   { "annotations": [ … ] }
//! POST   /v1/orgs/<org>/repositories/<id>/pulls/<number>/annotations
//!          { "path": "api/src/lib.rs", "side": "head", "startLine": 40, "endLine": 42,
//!            "commit": "9f3c1d2", "body": "Why twice?" or null }                       → 201
//! PUT    /v1/orgs/<org>/annotations/<id>             { "body": "Why twice here?" or null }
//! PUT    /v1/orgs/<org>/annotations/<id>/resolved    { "resolved": true }
//! DELETE /v1/orgs/<org>/annotations/<id>
//! POST   /v1/orgs/<org>/annotations/<id>/replies     { "body": "Fixed." }               → 201
//! PUT    /v1/orgs/<org>/annotation-replies/<id>      { "body": "Fixed in 9f3c1d2." }
//! DELETE /v1/orgs/<org>/annotation-replies/<id>
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::annotations::{
    Annotation, Annotations, MAX_ANNOTATIONS, MAX_REPLIES, Reply, Side, lines_problem, path_problem,
};
use xsocial_core::comments::body_of;

use crate::Call;
use crate::diffs::github::is_commit;
use crate::http::{self, Refusal};
use crate::models::annotations::annotation::{NewAnnotation, threaded};
use crate::models::members::Role;
use crate::repositories::found;
use crate::{orgs, random};

/// An annotation made: its file, side, lines and commit, and its comment, if it has one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct New {
    path: String,
    side: Side,
    start_line: u32,
    end_line: u32,
    commit: String,
    body: Option<String>,
}

/// An annotation's comment, edited: its new text, or null to only highlight its lines.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commented {
    body: Option<String>,
}

/// An annotation resolved (`true`) or opened again (`false`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resolved {
    resolved: bool,
}

/// A reply's text, written or edited.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    body: String,
}

/// `GET /v1/orgs/<org>/repositories/<id>/pulls/<number>/annotations`: the PR's annotations,
/// oldest first, each with its replies, for any member. A 404 for no such repository or number.
pub async fn list(
    org: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repository = found(call, org, repository).await?;
    let number = pull_number(number)?;

    // The annotations, then all their replies in one read, each moved under its own.
    let annotations = call
        .db
        .annotations()
        .of_pull(org, &repository.id, number)
        .await?;
    let replies = call
        .db
        .annotation_replies()
        .of_pull(org, &repository.id, number)
        .await?;
    let annotations = threaded(annotations, replies);
    Ok(http::json(200, &Annotations { annotations })?)
}

/// `POST /v1/orgs/<org>/repositories/<id>/pulls/<number>/annotations`: highlights lines of the
/// PR's file as the member, with a comment or without; the annotation, with no replies. A 404 for
/// no such repository or number; a 400 for a path, lines, commit or comment out of bounds; a 409
/// once the PR holds 1,000.
pub async fn add(
    org: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let made: New = http::body(request).await?;
    let body = comment_of(made.body.as_deref())?;
    checked(&made)?;
    let repository = found(call, org, repository).await?;
    let number = pull_number(number)?;

    let id = random::id()?;
    let new = NewAnnotation {
        id: &id,
        repository: &repository.id,
        number,
        path: &made.path,
        side: made.side,
        lines: (made.start_line, made.end_line),
        commit: &made.commit,
        member: &entered.user,
        body,
    };
    let added = call
        .db
        .annotations()
        .add(org, &new, call.now)
        .await?
        .ok_or_else(|| {
            Refusal::new(
                409,
                format!("A pull request holds at most {MAX_ANNOTATIONS} annotations."),
            )
        })?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/annotations/<id>`: puts a new comment in place of the annotation's, or
/// none to only highlight its lines; its maker only (a 403 for anyone else). The annotation, with
/// its replies. A 404 for no such annotation; a 400 for a comment out of bounds.
pub async fn edit(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let commented: Commented = http::body(request).await?;
    let body = comment_of(commented.body.as_deref())?;
    let annotation = existing(call, org, id).await?;
    if annotation.created_by != entered.user {
        return Err(Refusal::new(403, "Only its maker edits an annotation."));
    }
    let edited = call
        .db
        .annotations()
        .edit(org, id, body, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &with_replies(call, org, edited).await?)?)
}

/// `PUT /v1/orgs/<org>/annotations/<id>/resolved`: resolves the annotation as the member, or
/// opens it again, for any member; one resolved already keeps who resolved it first. The
/// annotation, with its replies. A 404 for no such annotation.
pub async fn resolve(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let resolved: Resolved = http::body(request).await?;
    let member = resolved.resolved.then_some(entered.user.as_str());
    let annotation = call
        .db
        .annotations()
        .resolve(org, id, member, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(
        200,
        &with_replies(call, org, annotation).await?,
    )?)
}

/// `DELETE /v1/orgs/<org>/annotations/<id>`: removes the annotation and its replies; its maker or
/// an admin (a 403 for any other member). A 404 for no such annotation.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let annotation = existing(call, org, id).await?;
    if annotation.created_by != entered.user && entered.role != Role::Admin {
        return Err(Refusal::new(
            403,
            "Only its maker or an admin removes an annotation.",
        ));
    }
    if !call.db.annotations().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/annotations/<id>/replies`: replies under the annotation as the member;
/// the reply. A 404 for no such annotation; a 400 for a text that isn't 1 to 10,000 characters; a
/// 409 once its thread holds 500.
pub async fn reply(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: Written = http::body(request).await?;
    let body = body_of(&written.body).map_err(|problem| Refusal::new(400, problem))?;
    let annotation = existing(call, org, id).await?;

    let reply_id = random::id()?;
    let added = call
        .db
        .annotation_replies()
        .add(
            org,
            (&reply_id, &annotation.id),
            &entered.user,
            body,
            call.now,
        )
        .await?
        .ok_or_else(|| {
            Refusal::new(
                409,
                format!("An annotation's thread holds at most {MAX_REPLIES} replies."),
            )
        })?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/annotation-replies/<id>`: puts a new text in place of the reply's; its
/// writer only (a 403 for anyone else). A 404 for no such reply; a 400 as for writing one.
pub async fn edit_reply(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let written: Written = http::body(request).await?;
    let body = body_of(&written.body).map_err(|problem| Refusal::new(400, problem))?;
    let reply = existing_reply(call, org, id).await?;
    if reply.created_by != entered.user {
        return Err(Refusal::new(403, "Only its writer edits a reply."));
    }
    let edited = call
        .db
        .annotation_replies()
        .edit(org, id, body, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &edited)?)
}

/// `DELETE /v1/orgs/<org>/annotation-replies/<id>`: removes the reply; its writer or an admin (a
/// 403 for any other member). A 404 for no such reply.
pub async fn remove_reply(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let reply = existing_reply(call, org, id).await?;
    if reply.created_by != entered.user && entered.role != Role::Admin {
        return Err(Refusal::new(
            403,
            "Only its writer or an admin removes a reply.",
        ));
    }
    if !call.db.annotation_replies().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// A pull request's number from its path: "118" → 118; anything else (none is numbered 0) is no
/// such pull request, a 404.
fn pull_number(text: &str) -> Result<u32, Refusal> {
    text.parse()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(Refusal::not_found)
}

/// An annotation's comment as kept: none for none, else trimmed, 1 to 10,000 characters (a 400
/// otherwise). `Some(" Why? ")` → `Some("Why?")`; `None` → `None`; `Some("  ")` → a 400.
fn comment_of(body: Option<&str>) -> Result<Option<&str>, Refusal> {
    body.map(body_of)
        .transpose()
        .map_err(|problem| Refusal::new(400, problem))
}

/// A 400 when an annotation's path, lines or commit are out of bounds: a path of 1 to 1,000
/// characters, lines from 1 up spanning at most 1,000, a commit as GitHub names one ("9f3c1d2").
fn checked(made: &New) -> Result<(), Refusal> {
    let problem = path_problem(&made.path)
        .or_else(|| lines_problem(made.start_line, made.end_line))
        .or_else(|| {
            (!is_commit(&made.commit)).then(|| "a commit is 7 to 40 hex digits".to_string())
        });
    match problem {
        Some(problem) => Err(Refusal::new(400, problem)),
        None => Ok(()),
    }
}

/// `annotation` with its thread's replies, as the routes changing it answer it.
async fn with_replies(
    call: &Call<'_>,
    org: &str,
    mut annotation: Annotation,
) -> Result<Annotation, Refusal> {
    annotation.replies = call
        .db
        .annotation_replies()
        .of_annotation(org, &annotation.id)
        .await?;
    Ok(annotation)
}

/// `org`'s annotation `id`; a 404 when it has none.
async fn existing(call: &Call<'_>, org: &str, id: &str) -> Result<Annotation, Refusal> {
    call.db
        .annotations()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// `org`'s reply `id`; a 404 when it has none.
async fn existing_reply(call: &Call<'_>, org: &str, id: &str) -> Result<Reply, Refusal> {
    call.db
        .annotation_replies()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(path: &str, (start_line, end_line): (u32, u32), commit: &str) -> New {
        New {
            path: path.to_string(),
            side: Side::Head,
            start_line,
            end_line,
            commit: commit.to_string(),
            body: None,
        }
    }

    #[test]
    fn reads_a_pull_requests_number_from_one_up() {
        assert_eq!(pull_number("118").ok(), Some(118));
        assert!(pull_number("0").is_err());
        assert!(pull_number("-1").is_err());
        assert!(pull_number("abc").is_err());
    }

    #[test]
    fn keeps_a_comment_trimmed_or_none() {
        assert_eq!(comment_of(Some(" Why? ")).ok(), Some(Some("Why?")));
        assert_eq!(comment_of(None).ok(), Some(None));
        assert!(comment_of(Some("  ")).is_err());
    }

    #[test]
    fn takes_a_path_lines_and_a_commit_within_bounds() {
        assert!(checked(&made("api/src/lib.rs", (40, 42), "9f3c1d2")).is_ok());
        assert!(checked(&made("", (40, 42), "9f3c1d2")).is_err());
        assert!(checked(&made("a.rs", (0, 2), "9f3c1d2")).is_err());
        assert!(checked(&made("a.rs", (4, 2), "9f3c1d2")).is_err());
        assert!(checked(&made("a.rs", (1, 2), "main")).is_err());
    }
}
