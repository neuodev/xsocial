//! The org's GitHub repositories (routes.rs), which its agent reads as the source of truth on its
//! product, with the org's GitHub token (its secret `github-token`, src/settings.rs). Any member
//! reads the list, as their agent does; only the org's admins change it, as they set the token
//! that reads them (the agent's questions of them: src/github.rs). Every route enters the org
//! first (orgs.rs, `enter`): a 404 for anyone outside it. The rules are packages/core's
//! (`github`).
//!
//! ```json
//! GET    /v1/orgs/<org>/repositories       { "repositories": [ { "id": "…", "owner": "acme", … } ] }
//! POST   /v1/orgs/<org>/repositories       { "repository": "https://github.com/acme/app",
//!                                            "description": "The desktop app and API",
//!                                            "context": "Features ship as PRs merged into main." }
//! 201                                      { "id": "…", "owner": "acme", "name": "app", … }
//! PUT    /v1/orgs/<org>/repositories/<id>  { "description": "…", "context": null }
//! DELETE /v1/orgs/<org>/repositories/<id>
//! GET    /v1/orgs/<org>/repositories/<id>/layers   { "layers": [ { "name": "Schema", … } ] }
//! PUT    /v1/orgs/<org>/repositories/<id>/layers   the whole list in its order, a kept layer by
//!                                                   its "id", a new one without: { "layers": … }
//! ```
//!
//! A repository's layers (docs/pulls.md, §3) order its pull requests' changed files: any member
//! reads them, its admins set them, the whole list at once (core's `layers`), each keeping its
//! id through renames and moves.

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::github::{MAX_REPOSITORIES, Name, Repositories, Repository, check_text};
use xsocial_core::layers::{Layer, Layers, NewLayer, NewLayers, check_layers, tidied};

use crate::Call;
use crate::diffs::snapshot::snapshot_key;
use crate::http::{self, Refusal, sentence};
use crate::models::repositories::{Refused, Said};
use crate::settings::admin;
use crate::{orgs, random};

/// `POST /v1/orgs/<org>/repositories`: its name and what is said of it, as [`Text`] (serde
/// can't refuse unknown fields through a flattened one).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewRepository {
    /// Its name or address, as copied from GitHub: "acme/app", "https://github.com/acme/app".
    repository: String,
    description: String,
    #[serde(default)]
    context: Option<String>,
}

/// What is said of a repository, as added or changed (`PUT /v1/orgs/<org>/repositories/<id>`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    description: String,
    /// Blank, `null` or left out for nothing.
    #[serde(default)]
    context: Option<String>,
}

/// `GET /v1/orgs/<org>/repositories`: the org's repositories, by owner and name.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repositories = call.db.repositories().list(org).await?;
    Ok(http::json(200, &Repositories { repositories })?)
}

/// `POST /v1/orgs/<org>/repositories`: lists a repository, for the org's admins. A 400 for a
/// name or address that is no repository on GitHub, or a description core's `check_text`
/// refuses; a 409 for one listed already, whatever its case, or a list already of the most.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;

    // What was asked: a repository GitHub would name so, and what is said of it, trimmed.
    let NewRepository {
        repository,
        description,
        context,
    } = http::body(request).await?;
    let named =
        Name::parse(&repository).map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let text = Text {
        description,
        context,
    };
    let context = checked(&text)?;
    let said = Said {
        description: text.description.trim(),
        context: context.as_deref(),
    };

    // Listed, unless it is already or the list is full, each said its own way.
    let id = random::id()?;
    let added = call
        .db
        .repositories()
        .add(org, &id, &named, &said, (&entered.user, call.now))
        .await?;
    match added {
        Ok(repository) => Ok(http::json(201, &repository)?),
        Err(Refused::Listed) => Err(Refusal::new(
            409,
            format!("{} is listed already.", named.full_name()),
        )),
        Err(Refused::Full) => Err(Refusal::new(
            409,
            format!("An org lists at most {MAX_REPOSITORIES} repositories; remove one first."),
        )),
    }
}

/// `PUT /v1/orgs/<org>/repositories/<id>`: says anew what a repository is, for the org's admins;
/// its owner and name stay (another repository is added as one of its own). A 400 as for adding
/// one; a 404 for no such repository.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;

    // What is said of it now, checked and trimmed as when it was added.
    let body: Text = http::body(request).await?;
    let context = checked(&body)?;
    let said = Said {
        description: body.description.trim(),
        context: context.as_deref(),
    };

    let updated = call
        .db
        .repositories()
        .update(org, id, &said, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &updated)?)
}

/// `DELETE /v1/orgs/<org>/repositories/<id>`: takes a repository off the list, for the org's
/// admins, its layers, links and diffs with it, and its diffs' snapshots from R2; a 404 for no
/// such repository.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;

    // Its diffs' ids read before its rows go (they cascade), for their snapshots to go after.
    let diffs = call.db.diffs().ids_of_repository(org, id).await?;
    if !call.db.repositories().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    for diff in diffs {
        call.files.delete(snapshot_key(org, &diff)).await?;
    }
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/repositories/<id>/layers`: the repository's layers, in their order, for
/// any member; none until an admin sets them. A 404 for no such repository.
pub async fn layers(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repository = found(call, org, id).await?;
    let layers = call.db.layers().list(org, &repository.id).await?;
    Ok(http::json(200, &Layers { layers })?)
}

/// `PUT /v1/orgs/<org>/repositories/<id>/layers`: puts the list given in place of the
/// repository's layers, whole and in its order, for the org's admins, a kept layer by its id, a
/// new one given a new id; the layers as kept, trimmed, with their ids. A 400 for a list core's
/// `check_layers` refuses, saying why, or an id the repository has no layer of; a 404 for no
/// such repository.
pub async fn set_layers(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let repository = found(call, org, id).await?;

    // The list as it will be kept, trimmed, refused as a whole when one layer won't do.
    let asked: NewLayers = http::body(request).await?;
    let given = tidied(&asked.layers);
    if let Some(problem) = check_layers(&given) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }

    // Each with its id: a kept layer's, which must be one of this repository's, or a new one's.
    let kept = call.db.layers().list(org, &repository.id).await?;
    let mut layers = Vec::with_capacity(given.len());
    for layer in given {
        layers.push(Layer {
            id: id_of(&layer, &kept)?,
            name: layer.name,
            description: layer.description,
        });
    }

    call.db
        .layers()
        .replace(org, &repository.id, &layers)
        .await?;
    Ok(http::json(200, &Layers { layers })?)
}

/// The id `layer` is kept under: the one it was given, when it is one of `kept`'s, or a new one
/// for a layer given none; a 400 for an id this repository has no layer of.
///
/// | given id | kept ids | id                 |
/// | -------- | -------- | ------------------ |
/// | `l1`     | l1, l2   | `l1`               |
/// | none     | l1, l2   | a new one          |
/// | `l9`     | l1, l2   | "No layer l9 …"    |
fn id_of(layer: &NewLayer, kept: &[Layer]) -> Result<String, Refusal> {
    match &layer.id {
        Some(id) if kept.iter().any(|kept| kept.id == *id) => Ok(id.clone()),
        Some(id) => Err(Refusal::bad_request(format!(
            "No layer {id} in this repository: leave a new layer's id out."
        ))),
        None => Ok(random::id()?),
    }
}

/// `org`'s repository `id`; a 404 when it lists none so (at most 20: read from its list). Its
/// layers' routes here, and its pull requests' diffs (src/diffs/).
pub(crate) async fn found(call: &Call<'_>, org: &str, id: &str) -> Result<Repository, Refusal> {
    call.db
        .repositories()
        .list(org)
        .await?
        .into_iter()
        .find(|repository| repository.id == id)
        .ok_or_else(Refusal::not_found)
}

/// The context as kept (trimmed, `None` when blank), or a 400 saying why what is said of the
/// repository won't do (packages/core, `github::check_text`).
///
/// | description | context        | result               |
/// | ----------- | -------------- | -------------------- |
/// | `"The app"` | `Some(" x ")`  | `Ok(Some("x"))`      |
/// | `"The app"` | `Some("  ")`   | `Ok(None)`           |
/// | `"  "`      | any            | a 400                |
fn checked(text: &Text) -> Result<Option<String>, Refusal> {
    if let Some(problem) = check_text(&text.description, text.context.as_deref()) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }

    // Trimmed, and blank taken as none.
    let context = text
        .context
        .as_deref()
        .map(str::trim)
        .filter(|context| !context.is_empty())
        .map(str::to_string);
    Ok(context)
}
