//! An org's lead tags and company tags (routes.rs): listing, adding, changing and removing each
//! set's, and setting a lead's or a company's tags (docs/cloud.md, §2). They are the org's, so
//! any member may do each; every route enters the org first (orgs.rs, `enter`): a 404 for anyone
//! outside it. Each tag is a name and what it means, which the agent can tag by.
//!
//! ```json
//! POST /v1/orgs/<org>/lead-tags          { "name": "Decision maker",
//!                                          "description": "Signs off on what their team buys." }
//! 201                                    { "id": "…", "name": "Decision maker", "description": "…",
//!                                          "createdBy": "…", "createdAt": …, "updatedAt": … }
//! PUT  /v1/orgs/<org>/leads/<id>/tags    { "tagIds": ["<decision maker>"] }
//! 200                                    { "id": "…", "linkedinUrl": "…", …, "tagIds": ["…"] }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::tagging::{Subject, check};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::tagging::tags::{SubjectTag, Text};
use crate::{orgs, random};

/// The most tags one lead or company may be given at once.
const MAX_TAGS: usize = 100;

/// `POST /v1/orgs/<org>/lead-tags` (or `company-tags`) and `PUT …/<id>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagText {
    name: String,
    description: String,
}

/// `PUT /v1/orgs/<org>/leads/<id>/tags` and `…/companies/<id>/tags`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ToSet {
    /// Every tag it has from now on: none takes them all off.
    tag_ids: Vec<String>,
}

#[derive(Serialize)]
struct TagList {
    tags: Vec<SubjectTag>,
}

/// `GET /v1/orgs/<org>/lead-tags` (or `company-tags`): the set's tags, in the order added.
pub async fn list(
    subject: Subject,
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let tags = call.db.subject_tags(subject).list(org).await?;
    Ok(http::json(200, &TagList { tags })?)
}

/// `POST /v1/orgs/<org>/lead-tags` (or `company-tags`): adds a tag; a 400 for a name or
/// description that won't do, a 409 when one of the set is named so already.
pub async fn add(
    subject: Subject,
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: TagText = http::body(request).await?;
    let text = checked(subject, &body)?;

    let id = random::id()?;
    let tag = call
        .db
        .subject_tags(subject)
        .add(org, &id, text, &entered.user, call.now)
        .await?
        .ok_or_else(|| taken(&body.name))?;
    Ok(http::json(201, &tag)?)
}

/// `PUT /v1/orgs/<org>/lead-tags/<id>` (or `company-tags`): renames and redescribes a tag; a
/// 404 for no such tag, a 409 when another of the set is named so already.
pub async fn update(
    subject: Subject,
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: TagText = http::body(request).await?;
    let text = checked(subject, &body)?;

    let tags = call.db.subject_tags(subject);
    if let Some(tag) = tags.update(org, id, text, call.now).await? {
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

/// `DELETE /v1/orgs/<org>/lead-tags/<id>` (or `company-tags`): removes a tag, taking it off
/// every lead (or company) it was on; a 404 for no such tag.
pub async fn remove(
    subject: Subject,
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.subject_tags(subject).remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `PUT /v1/orgs/<org>/leads/<id>/tags`: sets the lead's tags to exactly those given, the org's
/// lead tags, and answers the lead; a 404 for no such lead (or one removed), a 400 for an id that
/// is none of the org's lead tags, or more than 100.
pub async fn set_on_lead(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    set(Subject::Lead, org, lead, request, call).await?;
    let lead = call
        .db
        .leads()
        .get(org, lead)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &lead)?)
}

/// `PUT /v1/orgs/<org>/companies/<id>/tags`: sets the company's tags to exactly those given, the
/// org's company tags, and answers the company; a 404 for no such company, a 400 for an id that
/// is none of the org's company tags, or more than 100.
pub async fn set_on_company(
    org: &str,
    company: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    set(Subject::Company, org, company, request, call).await?;
    let company = call
        .db
        .companies()
        .get(org, company)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &company)?)
}

// --- What the actions share -----------------------------------------------------------------

/// Sets the tags `org`'s lead or company `tagged` has to the body's, after checking each is one
/// of the org's tags of `subject` and that `tagged` is there: the old off and the new on in one
/// batch.
async fn set(
    subject: Subject,
    org: &str,
    tagged: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<(), Refusal> {
    let body: ToSet = http::body(request).await?;
    if body.tag_ids.len() > MAX_TAGS {
        return Err(Refusal::bad_request(format!(
            "At most {MAX_TAGS} tags at a time."
        )));
    }

    let links = call.db.subject_tag_links(subject);
    if !links.exists(org, tagged).await? {
        return Err(Refusal::not_found());
    }
    // An id that is none of this set's: "No lead tag of the org's has the id nope."
    if let Some(unknown) = links.unknown(org, &body.tag_ids).await?.first() {
        return Err(Refusal::bad_request(format!(
            "No {} tag of the org's has the id {unknown}.",
            subject.as_str()
        )));
    }

    let db = call.db;
    db.batch(links.set(org, tagged, &body.tag_ids)?.into())
        .await?;
    Ok(())
}

/// The tag's text, or a 400 saying why it won't do (packages/core, tagging::check).
fn checked(subject: Subject, body: &TagText) -> Result<Text<'_>, Refusal> {
    match check(subject, &body.name, &body.description) {
        Some(problem) => Err(Refusal::bad_request(sentence(&problem))),
        None => Ok(Text {
            name: &body.name,
            description: &body.description,
        }),
    }
}

fn taken(name: &str) -> Refusal {
    Refusal::new(
        409,
        format!("A tag named \"{}\" exists already.", name.trim()),
    )
}
