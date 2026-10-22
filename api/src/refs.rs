//! Refs (routes.rs): posts the org's members save as references for their own, from any author,
//! as the Chrome extension's panel shows them beside a LinkedIn page that lists posts. The org's:
//! any member saves one, brings it up to date, notes it or removes it. Every route enters the org
//! first (orgs.rs, `enter`): a 404 for anyone outside it. How a post is saved is packages/core's
//! (`refs`), as on the desktop.
//!
//! ```text
//! POST   /v1/orgs/<org>/refs              { "urn": "urn:li:activity:…", "url": "…", "author": { … }, … }
//! POST   /v1/orgs/<org>/refs/among        { "urns": ["urn:li:activity:…", …] }
//! PUT    /v1/orgs/<org>/refs/<id>/note    { "note": "Open with a question, like this." }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::refs::{Post, filled};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::refs::Ref;
use crate::orgs;
use crate::random;

/// The most posts a page is asked about at once.
const MAX_URNS: usize = 100;

/// The longest note, in characters.
const MAX_NOTE: usize = 2000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Urns {
    urns: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    note: Option<String>,
}

#[derive(Serialize)]
struct Refs {
    refs: Vec<Ref>,
}

/// `POST /v1/orgs/<org>/refs`: saves a post a page shows as a ref of the org's, or, saved
/// already, brings it up to date with what the page shows now. Its words are trimmed, a blank
/// one none. A 400 for a URN that is not a LinkedIn post's, or a time not rounded to a positive
/// unit.
pub async fn save(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let post: Post = http::body(request).await?;
    if let Some(problem) = post.problem() {
        return Err(Refusal::bad_request(problem));
    }
    let id = random::id()?;
    let saved = call
        .db
        .refs()
        .save(org, &id, &entered.user, &post.tidy(), call.now)
        .await?;
    Ok(http::json(200, &saved)?)
}

/// `GET /v1/orgs/<org>/refs`: the org's refs, the latest saved first.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let refs = call.db.refs().list(org).await?;
    Ok(http::json(200, &Refs { refs })?)
}

/// `POST /v1/orgs/<org>/refs/among`: the refs among the posts a page shows, by their URNs, in
/// the page's order; none for posts never saved. What the extension's panel marks "Saved".
pub async fn among(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Urns = http::body(request).await?;
    if body.urns.len() > MAX_URNS {
        return Err(Refusal::bad_request(format!(
            "Ask about at most {MAX_URNS} posts at once."
        )));
    }
    let mut refs = call.db.refs().among(org, &body.urns).await?;
    refs.sort_by_key(|saved| body.urns.iter().position(|urn| *urn == saved.post.urn));
    Ok(http::json(200, &Refs { refs })?)
}

/// `PUT /v1/orgs/<org>/refs/<id>/note`: writes the note on a ref: why it was saved, what to take
/// from it. Trimmed; a blank one, or none, takes it off. A 400 for one over 2,000 characters.
pub async fn note(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Note = http::body(request).await?;
    let note = filled(body.note);
    if note
        .as_deref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE)
    {
        return Err(Refusal::bad_request(format!(
            "A note is at most {MAX_NOTE} characters."
        )));
    }
    let noted = call
        .db
        .refs()
        .set_note(org, id, note.as_deref())
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &noted)?)
}

/// `DELETE /v1/orgs/<org>/refs/<id>`: forgets a ref.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.refs().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}
