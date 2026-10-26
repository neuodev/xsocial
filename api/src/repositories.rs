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
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::github::{MAX_REPOSITORIES, Repository as Named, check_text};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::repositories::{Refused, Repository, Said};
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

#[derive(Serialize)]
struct RepositoryList {
    repositories: Vec<Repository>,
}

/// `GET /v1/orgs/<org>/repositories`: the org's repositories, by owner and name.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repositories = call.db.repositories().list(org).await?;
    Ok(http::json(200, &RepositoryList { repositories })?)
}

/// `POST /v1/orgs/<org>/repositories`: lists a repository, for the org's admins. A 400 for a
/// name or address that is no repository on GitHub, or a description core's `check_text`
/// refuses; a 409 for one listed already, whatever its case, or a list already of the most.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let NewRepository {
        repository,
        description,
        context,
    } = http::body(request).await?;
    let named =
        Named::parse(&repository).map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let text = Text {
        description,
        context,
    };
    let context = checked(&text)?;
    let said = Said {
        description: text.description.trim(),
        context: context.as_deref(),
    };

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
/// admins; a 404 for no such repository.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    if !call.db.repositories().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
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
    let context = text
        .context
        .as_deref()
        .map(str::trim)
        .filter(|context| !context.is_empty())
        .map(str::to_string);
    Ok(context)
}
