//! The notes on an org's leads (routes.rs): what members taught Claude about engaging with each.
//! Any member reads and writes them; only a note's author changes or removes it. Every route
//! enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```json
//! POST /v1/orgs/<org>/leads/<lead>/notes   { "text": "Met at a meetup; prefers Arabic." }
//! 201                                      { "id": "…", "leadId": "…", "memberId": "…",
//!                                            "text": "Met at a meetup; prefers Arabic.",
//!                                            "createdAt": 1791000000000 }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::notes::Note;
use crate::{orgs, random};

/// The longest note, in characters: a note is a line or two, read with every proposal.
const MAX_CHARS: usize = 2000;

/// `POST /v1/orgs/<org>/leads/<lead>/notes` and `PUT /v1/orgs/<org>/notes/<id>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteText {
    text: String,
}

#[derive(Serialize)]
struct NoteList {
    notes: Vec<Note>,
}

/// `GET /v1/orgs/<org>/leads/<lead>/notes`: a lead's notes, oldest first; a 404 for no such lead.
pub async fn list(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    call.db
        .leads()
        .get(org, lead)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let notes = call.db.notes().of_lead(org, lead).await?;
    Ok(http::json(200, &NoteList { notes })?)
}

/// `POST /v1/orgs/<org>/leads/<lead>/notes`: writes a note on a lead, removed or not; a 404 for
/// no such lead.
pub async fn add(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NoteText = http::body(request).await?;
    let text = checked(&body.text)?;
    call.db
        .leads()
        .get(org, lead)
        .await?
        .ok_or_else(Refusal::not_found)?;

    let id = random::id()?;
    let note = call
        .db
        .notes()
        .add(org, lead, &id, &entered.user, text, call.now)
        .await?;
    Ok(http::json(201, &note)?)
}

/// `PUT /v1/orgs/<org>/notes/<id>`: rewrites one's own note; a 404 for no such note, or another
/// member's.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NoteText = http::body(request).await?;
    let text = checked(&body.text)?;
    let note = call
        .db
        .notes()
        .update(org, id, &entered.user, text, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &note)?)
}

/// `DELETE /v1/orgs/<org>/notes/<id>`: removes one's own note; a 404 for no such note, or
/// another member's.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    if !call.db.notes().remove(org, id, &entered.user).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// A note's text, trimmed: some text, at most [`MAX_CHARS`], or a 400.
fn checked(text: &str) -> Result<&str, Refusal> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Refusal::bad_request("A note needs some text."));
    }
    if text.chars().count() > MAX_CHARS {
        return Err(Refusal::bad_request(format!(
            "A note is at most {MAX_CHARS} characters."
        )));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_some_text_trimmed_up_to_2000_characters() {
        assert_eq!(checked("  Met at a meetup. ").unwrap(), "Met at a meetup.");
        assert_eq!(checked(" \n").unwrap_err().status, 400);
        assert!(checked(&"ع".repeat(MAX_CHARS)).is_ok());
        assert_eq!(checked(&"x".repeat(MAX_CHARS + 1)).unwrap_err().status, 400);
    }
}
