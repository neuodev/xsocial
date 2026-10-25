//! The org's ideas (routes.rs): what its members mean to write about, on the Ideas board, each
//! with its content tags and the refs that go with it.
//!
//! ```text
//! GET    /v1/orgs/<org>/ideas?group=&tag=&search=&from=&limit=   a page, in the board's order
//! POST   /v1/orgs/<org>/ideas              { "body": "Why we hire slowly", "groupId": null,
//!                                            "tagIds": ["…"], "refIds": ["…"] }   → 201, on top
//! GET    /v1/orgs/<org>/ideas/<id>
//! PUT    /v1/orgs/<org>/ideas/<id>         { "body": "…" } and/or { "tagIds": […] }, { "refIds": […] }
//! PUT    /v1/orgs/<org>/ideas/<id>/place   { "groupId": "…", "index": 0 }   0 for the top
//! DELETE /v1/orgs/<org>/ideas/<id>
//! ```

use serde::Deserialize;
use worker::{Request, Response};

use super::{groups, ids_problem};
use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::content::ideas::{Change, Filter, NewIdea};
use crate::models::leads::MAX_WORDS;
use crate::{orgs, random};

/// The longest idea, in characters, as the table's CHECK allows.
pub const MAX_BODY: usize = 20_000;

/// The most tags, and refs, one idea has.
pub const MAX_TAGS: usize = 20;
pub const MAX_REFS: usize = 50;

/// `POST /v1/orgs/<org>/ideas`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Added {
    body: String,
    /// Its group; none for the board's first.
    #[serde(default)]
    group_id: Option<String>,
    #[serde(default)]
    tag_ids: Vec<String>,
    #[serde(default)]
    ref_ids: Vec<String>,
}

/// `PUT /v1/orgs/<org>/ideas/<id>`: what it gives changes, what it leaves out stays.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Changed {
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    tag_ids: Option<Vec<String>>,
    #[serde(default)]
    ref_ids: Option<Vec<String>>,
}

/// `PUT /v1/orgs/<org>/ideas/<id>/place`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Place {
    group_id: String,
    /// From the top: 0 is the top; past the bottom is the bottom.
    index: usize,
}

/// `GET /v1/orgs/<org>/ideas`: a page of the org's ideas, in the board's order (by group left to
/// right, then top to bottom), kept to a `group`, a `tag`, and those holding every word of
/// `search` in their text, each when given.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let search = http::query(request, "search")?;
    let words: Vec<String> = search
        .as_deref()
        .unwrap_or("")
        .to_lowercase()
        .split_whitespace()
        .take(MAX_WORDS)
        .map(str::to_string)
        .collect();
    let group = http::query(request, "group")?;
    let tag = http::query(request, "tag")?;
    let filter = Filter {
        group: group.as_deref(),
        tag: tag.as_deref(),
        words: &words,
    };
    let asked = http::page(request)?;
    let page = call
        .db
        .ideas()
        .page(org, &filter, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/ideas/<id>`: one idea.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let idea = call
        .db
        .ideas()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &idea)?)
}

/// `POST /v1/orgs/<org>/ideas`: adds an idea on top of its group (the board's first when none
/// is given), written by the member, with its tags and refs. A 400 for a text that isn't 1 to
/// 20,000 characters, a group, tag or ref that isn't the org's, or one given twice.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Added = http::body(request).await?;
    let text = written(&body.body)?;
    linked(call, org, &body.tag_ids, &body.ref_ids).await?;
    let group = match body.group_id {
        Some(group) => known_group(call, org, group).await?,
        None => first_group(call, org).await?,
    };
    let id = random::id()?;
    let idea = NewIdea {
        id: &id,
        member: &entered.user,
        group: &group,
        body: text,
        tags: &body.tag_ids,
        refs: &body.ref_ids,
    };
    let added = call.db.ideas().add(org, &idea, call.now).await?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/ideas/<id>`: changes an idea's text, its tags or its refs, each in place
/// of what it had; any member may, as ideas are the org's. A 404 for no such idea; a 400 as for
/// adding one.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Changed = http::body(request).await?;
    let text = body.body.as_deref().map(written).transpose()?;
    let no_ids = Vec::new();
    linked(
        call,
        org,
        body.tag_ids.as_ref().unwrap_or(&no_ids),
        body.ref_ids.as_ref().unwrap_or(&no_ids),
    )
    .await?;
    let change = Change {
        body: text,
        tags: body.tag_ids.as_deref(),
        refs: body.ref_ids.as_deref(),
    };
    let idea = call
        .db
        .ideas()
        .update(org, id, &change, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &idea)?)
}

/// `PUT /v1/orgs/<org>/ideas/<id>/place`: moves an idea into a group, at `index` from its top
/// (past the bottom, the bottom). A 404 for no such idea, a 400 for a group that isn't the
/// org's.
pub async fn place(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Place = http::body(request).await?;
    let group = known_group(call, org, body.group_id).await?;
    let idea = call
        .db
        .ideas()
        .place(org, id, &group, body.index, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &idea)?)
}

/// `DELETE /v1/orgs/<org>/ideas/<id>`: removes an idea, with its tags and links.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.ideas().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `text` trimmed, when it can be an idea's: 1 to 20,000 characters; a 400 otherwise.
fn written(text: &str) -> Result<&str, Refusal> {
    match body_problem(text) {
        Some(problem) => Err(Refusal::bad_request(sentence(&problem))),
        None => Ok(text.trim()),
    }
}

/// Why `text` (trimmed) can't be an idea's, or `None` when it can.
///
/// | text                     | result                                       |
/// | ------------------------ | -------------------------------------------- |
/// | `" Why we hire slowly "` | `None`                                       |
/// | `"  "`                   | "an idea needs a few words"                  |
/// | 20,001 characters        | "an idea is at most 20000 characters"        |
fn body_problem(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some("an idea needs a few words".to_string());
    }
    if text.chars().count() > MAX_BODY {
        return Some(format!("an idea is at most {MAX_BODY} characters"));
    }
    None
}

/// Refuses (400) tags or refs given twice, too many, or not the org's.
async fn linked(
    call: &Call<'_>,
    org: &str,
    tags: &[String],
    refs: &[String],
) -> Result<(), Refusal> {
    let problem = ids_problem(tags, "tags", MAX_TAGS, "an idea")
        .or_else(|| ids_problem(refs, "refs", MAX_REFS, "an idea"));
    if let Some(problem) = problem {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let tags = call.db.content_tags().missing(org, tags).await?;
    if let Some(tag) = tags.first() {
        return Err(Refusal::bad_request(format!("No such tag: {tag}.")));
    }
    let refs = call.db.ideas().missing_refs(org, refs).await?;
    if let Some(saved) = refs.first() {
        return Err(Refusal::bad_request(format!("No such ref: {saved}.")));
    }
    Ok(())
}

/// `group`, when it is one of the org's; a 400 otherwise.
async fn known_group(call: &Call<'_>, org: &str, group: String) -> Result<String, Refusal> {
    if call.db.idea_groups().find(org, &group).await?.is_none() {
        return Err(Refusal::bad_request(format!("No such group: {group}.")));
    }
    Ok(group)
}

/// The board's first group, made with the starting ones for an org with none yet.
async fn first_group(call: &Call<'_>, org: &str) -> Result<String, Refusal> {
    groups::groups(call, org)
        .await?
        .into_iter()
        .next()
        .map(|group| group.id)
        .ok_or_else(|| Refusal::internal("an org's board has no group"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_trimmed_text_of_1_to_20000_characters() {
        assert_eq!(body_problem(" Why we hire slowly "), None);
        assert_eq!(body_problem(&"x".repeat(MAX_BODY)), None);
        assert_eq!(
            body_problem("  \n "),
            Some("an idea needs a few words".to_string())
        );
        assert!(body_problem(&"x".repeat(MAX_BODY + 1)).is_some());
    }
}
