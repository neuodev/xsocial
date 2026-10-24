//! The Ideas board's groups (routes.rs): the columns the org names and orders, left to right.
//! An org starts with "New", "Drafting" and "Ready" (models/content/groups.rs, `STARTING`), and
//! always keeps one.
//!
//! ```text
//! GET    /v1/orgs/<org>/idea-groups          { "groups": [{ "id", "name": "New", "position": 0, "ideas": 3, … }] }
//! POST   /v1/orgs/<org>/idea-groups          { "name": "Published" }   → 201, on the right
//! PUT    /v1/orgs/<org>/idea-groups/order    { "ids": ["<ready>", "<new>", "<drafting>"] }
//! PUT    /v1/orgs/<org>/idea-groups/<id>     { "name": "Writing" }
//! DELETE /v1/orgs/<org>/idea-groups/<id>     its ideas go to the bottom of the first group left
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use super::name_problem;
use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::content::groups::{IdeaGroup, Removed};
use crate::{orgs, random};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    /// Every group, left to right.
    ids: Vec<String>,
}

#[derive(Serialize)]
struct Groups {
    groups: Vec<IdeaGroup>,
}

/// `GET /v1/orgs/<org>/idea-groups`: the org's groups, left to right, each with how many ideas
/// it holds; an org with none yet gets the starting ones first.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let groups = groups(call, org).await?;
    Ok(http::json(200, &Groups { groups })?)
}

/// The org's groups, as [`list`] answers them: the starting ones made for an org with none.
pub async fn groups(call: &Call<'_>, org: &str) -> Result<Vec<IdeaGroup>, Refusal> {
    let ids = [random::id()?, random::id()?, random::id()?];
    Ok(call.db.idea_groups().list(org, &ids, call.now).await?)
}

/// `POST /v1/orgs/<org>/idea-groups`: adds a group on the right; a 400 for a name that isn't 1
/// to 40 characters, a 409 when one is named so already, whatever its case.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Name = http::body(request).await?;
    named(&body.name)?;
    // Made first, so the new group goes to the right of the starting ones, not before them.
    groups(call, org).await?;
    let id = random::id()?;
    let group = call
        .db
        .idea_groups()
        .add(org, &id, &body.name, call.now)
        .await?
        .ok_or_else(|| taken(&body.name))?;
    Ok(http::json(201, &group)?)
}

/// `PUT /v1/orgs/<org>/idea-groups/<id>`: renames a group; a 404 for no such group, a 409 when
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
    let groups = call.db.idea_groups();
    if let Some(group) = groups.rename(org, id, &body.name, call.now).await? {
        return Ok(http::json(200, &group)?);
    }
    if groups.find(org, id).await?.is_none() {
        return Err(Refusal::not_found());
    }
    Err(taken(&body.name))
}

/// `PUT /v1/orgs/<org>/idea-groups/order`: orders the groups as `ids`, left to right, which must
/// be every one of the org's groups, each once (a 400 otherwise); the groups, as ordered.
pub async fn order(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Order = http::body(request).await?;
    let current: Vec<String> = groups(call, org)
        .await?
        .into_iter()
        .map(|group| group.id)
        .collect();
    if let Some(problem) = order_problem(&body.ids, &current) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    call.db
        .idea_groups()
        .order(org, &body.ids, call.now)
        .await?;
    let groups = groups(call, org).await?;
    Ok(http::json(200, &Groups { groups })?)
}

/// `DELETE /v1/orgs/<org>/idea-groups/<id>`: removes a group, its ideas moved to the bottom of
/// the first group left; a 404 for no such group, a 409 for the org's only one.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    match call.db.idea_groups().remove(org, id, call.now).await? {
        Removed::Gone { .. } => Ok(http::done()?),
        Removed::Missing => Err(Refusal::not_found()),
        Removed::Last => Err(Refusal::new(
            409,
            "The board keeps at least one group: add another before removing this one.",
        )),
    }
}

/// Why `ids` can't order the groups `current`, or `None` when they can: each of them once, and
/// nothing else.
///
/// | current | ids     | result                                   |
/// | ------- | ------- | ---------------------------------------- |
/// | a b c   | c a b   | `None`                                   |
/// | a b c   | a b     | "give every group, each once: …"         |
/// | a b c   | a b c c | "give every group, each once: …"         |
/// | a b c   | a b d   | "give every group, each once: …"         |
fn order_problem(ids: &[String], current: &[String]) -> Option<String> {
    let mut given = ids.to_vec();
    let mut known = current.to_vec();
    given.sort();
    known.sort();
    (given != known).then(|| {
        format!(
            "give every group, each once: the board has {}, and {} were given",
            current.len(),
            ids.len()
        )
    })
}

fn named(name: &str) -> Result<(), Refusal> {
    match name_problem(name, "group") {
        Some(problem) => Err(Refusal::bad_request(sentence(&problem))),
        None => Ok(()),
    }
}

fn taken(name: &str) -> Refusal {
    Refusal::new(
        409,
        format!("A group named \"{}\" exists already.", name.trim()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &str) -> Vec<String> {
        names.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn orders_every_group_each_once() {
        assert_eq!(order_problem(&ids("c a b"), &ids("a b c")), None);
        for wrong in ["a b", "a b c c", "a b d", ""] {
            assert!(
                order_problem(&ids(wrong), &ids("a b c")).is_some(),
                "{wrong}"
            );
        }
    }
}
