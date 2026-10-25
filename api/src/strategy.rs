//! Strategies (routes.rs; docs/strategy.md, §9): the org's, which every member reads and its
//! admins save, and each member's own, which they save and every member reads. A save is the
//! whole strategy, checked by core's rules (`xsocial_core::strategy::check`) and kept as its next
//! version (models/strategies.rs); saving it as it already is keeps none. Every route enters the
//! org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET /v1/orgs/<org>/strategy               { "strategy": { "positioning": { … }, … },
//!                                             "version": { "id", "number": 3, "savedBy", "savedAt" } }
//! PUT /v1/orgs/<org>/strategy               { "positioning": { … }, … }  the whole of it (admins)
//! GET /v1/orgs/<org>/strategy/versions      { "versions": [{ "strategy", "version" }], "next" }
//! GET /v1/orgs/<org>/me/strategy            the member's own, as the org's is answered
//! PUT /v1/orgs/<org>/me/strategy            { "role": "Head of Payroll Compliance", … }
//! GET /v1/orgs/<org>/me/strategy/versions
//! GET /v1/orgs/<org>/members/<id>/strategy  another member's, to read
//! GET|PUT|DELETE /v1/orgs/<org>/strategy/draft     what the admins are editing of the org's
//! GET|PUT|DELETE /v1/orgs/<org>/me/strategy/draft  what the member is editing of their own
//! DELETE /v1/orgs/<org>/strategy/versions/<id>     an older version of the org's (admins)
//! DELETE /v1/orgs/<org>/me/strategy/versions/<id>  an older version of the member's own
//! ```
//!
//! What is edited is saved as it is typed into the strategy's draft (models/drafts.rs), one a
//! strategy, never held to its limits; a PUT of the strategy publishes it, checked, as the next
//! version and drops the draft: `GET …/draft` → `{ "strategy": {…}, "basedOn": "<version>",
//! "updatedBy", "updatedAt" }`, or `null` when nothing is being edited.
//!
//! Before its first save a strategy is empty, its version `null`: `{ "strategy": {…}, "version":
//! null }`, every part of it empty.

use serde::Serialize;
use serde::de::DeserializeOwned;
use worker::{D1PreparedStatement, Request, Response};
use xsocial_core::strategy::check::{check_member_strategy, check_strategy};
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{Draft, History, Versioned};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::strategies::{Kept, Whose};
use crate::orgs;
use crate::random;
use crate::settings;

/// `GET /v1/orgs/<org>/strategy`: the org's strategy, for any member.
pub async fn org(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let current: Versioned<Strategy> = current(call, org, Whose::Org).await?;
    Ok(http::json(200, &current)?)
}

/// `PUT /v1/orgs/<org>/strategy`: saves the org's strategy, whole, for its admins. A 400 for one
/// past its limits, saying which: "At most 5 pillars."
pub async fn set_org(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    settings::admin(&entered)?;
    let strategy: Strategy = http::body(request).await?;
    if let Some(problem) = check_strategy(&strategy) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let saved = save(call, org, Whose::Org, &strategy, &entered.user).await?;
    Ok(http::json(200, &saved)?)
}

/// `GET /v1/orgs/<org>/strategy/versions`: a page of the org's strategy's versions, the latest
/// first (`?from=&limit=`).
pub async fn org_versions(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let history: History<Strategy> = history(call, org, Whose::Org, request).await?;
    Ok(http::json(200, &history)?)
}

/// `GET /v1/orgs/<org>/me/strategy`: the user's own strategy in the org.
pub async fn own(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let current: Versioned<MemberStrategy> =
        current(call, org, Whose::Member(&entered.user)).await?;
    Ok(http::json(200, &current)?)
}

/// `PUT /v1/orgs/<org>/me/strategy`: saves the user's own strategy, whole. A 400 for one past its
/// limits, saying which: "At most 3 traits."
pub async fn set_own(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let strategy: MemberStrategy = http::body(request).await?;
    if let Some(problem) = check_member_strategy(&strategy) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let whose = Whose::Member(&entered.user);
    let saved = save(call, org, whose, &strategy, &entered.user).await?;
    Ok(http::json(200, &saved)?)
}

/// `GET /v1/orgs/<org>/me/strategy/versions`: a page of the user's own strategy's versions, the
/// latest first (`?from=&limit=`).
pub async fn own_versions(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let whose = Whose::Member(&entered.user);
    let history: History<MemberStrategy> = history(call, org, whose, request).await?;
    Ok(http::json(200, &history)?)
}

/// `DELETE /v1/orgs/<org>/strategy/versions/<id>`: deletes an older version of the org's
/// strategy, for its admins. Answers `null`. A 404 for no version of the org's, a 409 for its
/// latest (see [`delete_version`]).
pub async fn delete_org_version(
    org: &str,
    version: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    settings::admin(&entered)?;
    delete_version(call, org, Whose::Org, version).await?;
    Ok(http::json(200, &serde_json::Value::Null)?)
}

/// `DELETE /v1/orgs/<org>/me/strategy/versions/<id>`: deletes an older version of the user's own
/// strategy. Answers `null`. A 404 for no version of theirs, a 409 for their latest.
pub async fn delete_own_version(
    org: &str,
    version: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let whose = Whose::Member(&entered.user);
    delete_version(call, org, whose, version).await?;
    Ok(http::json(200, &serde_json::Value::Null)?)
}

/// `GET /v1/orgs/<org>/members/<id>/strategy`: another member's strategy, for any member to read
/// (docs/strategy.md: every member reads every member's). A 404 for someone not in the org.
pub async fn member(
    org: &str,
    member: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if call.db.members().role(org, member).await?.is_none() {
        return Err(Refusal::not_found());
    }
    let current: Versioned<MemberStrategy> = current(call, org, Whose::Member(member)).await?;
    Ok(http::json(200, &current)?)
}

// --- Drafts: what is being edited, before it is published -------------------------------------

/// `GET /v1/orgs/<org>/strategy/draft`: the org's strategy as its admins are editing it, or
/// `null` when none is; for its admins, who alone edit it.
pub async fn org_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    settings::admin(&entered)?;
    let draft: Option<Draft<Strategy>> = draft(call, org, Whose::Org).await?;
    Ok(http::json(200, &draft)?)
}

/// `PUT /v1/orgs/<org>/strategy/draft`: saves the org's strategy as an admin is editing it,
/// whole, in the shape of a strategy but not held to its limits. Answers the draft as saved.
pub async fn set_org_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    settings::admin(&entered)?;
    let strategy: Strategy = http::body(request).await?;
    let saved = save_draft(call, org, Whose::Org, &strategy, &entered.user).await?;
    Ok(http::json(200, &saved)?)
}

/// `DELETE /v1/orgs/<org>/strategy/draft`: drops what the admins were editing of the org's
/// strategy, back to its latest version. Answers `null`, the draft there now.
pub async fn discard_org_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    settings::admin(&entered)?;
    call.db
        .batch(vec![call.db.drafts().discard(org, Whose::Org)?])
        .await?;
    Ok(http::json(200, &serde_json::Value::Null)?)
}

/// `GET /v1/orgs/<org>/me/strategy/draft`: the user's own strategy as they are editing it, or
/// `null` when they are not.
pub async fn own_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let whose = Whose::Member(&entered.user);
    let draft: Option<Draft<MemberStrategy>> = draft(call, org, whose).await?;
    Ok(http::json(200, &draft)?)
}

/// `PUT /v1/orgs/<org>/me/strategy/draft`: saves the user's own strategy as they are editing it,
/// whole, not held to its limits. Answers the draft as saved.
pub async fn set_own_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let strategy: MemberStrategy = http::body(request).await?;
    let whose = Whose::Member(&entered.user);
    let saved = save_draft(call, org, whose, &strategy, &entered.user).await?;
    Ok(http::json(200, &saved)?)
}

/// `DELETE /v1/orgs/<org>/me/strategy/draft`: drops what the user was editing of their own
/// strategy. Answers `null`.
pub async fn discard_own_draft(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let whose = Whose::Member(&entered.user);
    call.db
        .batch(vec![call.db.drafts().discard(org, whose)?])
        .await?;
    Ok(http::json(200, &serde_json::Value::Null)?)
}

/// `whose` strategy's draft in `org`, read as `T`; `None` when nothing is being edited.
async fn draft<T: DeserializeOwned>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
) -> Result<Option<Draft<T>>, Refusal> {
    let Some(kept) = call.db.drafts().get(org, whose).await? else {
        return Ok(None);
    };
    let strategy = serde_json::from_str(&kept.body).map_err(Refusal::internal)?;
    Ok(Some(Draft {
        strategy,
        based_on: kept.based_on,
        updated_by: kept.updated_by,
        updated_at: kept.updated_at,
    }))
}

/// Saves `strategy` as `whose` draft in `org`, by `by`: started from the latest version on its
/// first save. Answers it as it now is.
async fn save_draft<T: Serialize + DeserializeOwned>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
    strategy: &T,
    by: &str,
) -> Result<Option<Draft<T>>, Refusal> {
    let body = serde_json::to_string(strategy).map_err(Refusal::internal)?;
    let latest = call.db.strategies().latest(org, whose).await?;
    let based_on = latest.map(|kept| kept.version.id);
    call.db
        .drafts()
        .save(org, whose, &body, based_on.as_deref(), by, call.now)
        .await?;
    draft(call, org, whose).await
}

// --- What the actions share, with src/settings.rs and src/imports.rs ------------------------------

/// `whose` strategy in `org` as last saved, read as `T`; an empty one, of no version, before its
/// first save.
pub async fn current<T: DeserializeOwned + Default>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
) -> Result<Versioned<T>, Refusal> {
    match call.db.strategies().latest(org, whose).await? {
        Some(kept) => read(kept),
        None => Ok(Versioned {
            strategy: T::default(),
            version: None,
        }),
    }
}

/// Publishes `strategy` as `whose` next version in `org`, by `by`, unless it is the latest
/// already, and drops its draft either way, at once: what was being edited is now the strategy.
/// Answers it as it now is.
async fn save<T: Serialize + DeserializeOwned + Default>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
    strategy: &T,
    by: &str,
) -> Result<Versioned<T>, Refusal> {
    // The version, when there is a new one, then the draft's drop, in one atomic batch.
    let version = next_version(call, org, whose, strategy, by).await?;
    let statements = version
        .into_iter()
        .chain([call.db.drafts().discard(org, whose)?])
        .collect();
    call.db.batch(statements).await?;
    current(call, org, whose).await
}

/// The statement saving `strategy` as `whose` next version in `org`, by `by`, for the caller's
/// batch; `None` when it is the latest version already, so saving a strategy unchanged (an
/// autosave, the same settings sent twice) keeps no new version.
///
/// It is kept as serde writes it, every field in its order: two saves of one strategy are the
/// same text, whatever order their JSON came in.
pub async fn next_version<T: Serialize>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
    strategy: &T,
    by: &str,
) -> Result<Option<D1PreparedStatement>, Refusal> {
    let body = serde_json::to_string(strategy).map_err(Refusal::internal)?;
    let strategies = call.db.strategies();
    let latest = strategies.latest(org, whose).await?;
    if latest.is_some_and(|kept| kept.body == body) {
        return Ok(None);
    }
    let statement = strategies.save(&random::id()?, org, whose, &body, by, call.now)?;
    Ok(Some(statement))
}

/// Deletes the version `id` of `whose` strategy in `org`, the others keeping their numbers.
/// Refused for the latest, which is the strategy itself, everything written follows: another is
/// published first, after which this one may go.
///
/// | versions | deleting | answer                    | versions after |
/// | -------- | -------- | ------------------------- | -------------- |
/// | 3, 2, 1  | 2        | deleted                   | 3, 1           |
/// | 3, 2, 1  | 3        | 409, the current one      | 3, 2, 1        |
/// | 3, 2, 1  | another's | 404                      | 3, 2, 1        |
async fn delete_version(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
    id: &str,
) -> Result<(), Refusal> {
    let strategies = call.db.strategies();
    if !strategies.has(org, whose, id).await? {
        return Err(Refusal::not_found());
    }
    let latest = strategies.latest(org, whose).await?;
    if latest.is_some_and(|kept| kept.version.id == id) {
        return Err(Refusal::new(
            409,
            "The current version can't be deleted: publish another one first.",
        ));
    }
    call.db
        .batch(vec![strategies.delete(org, whose, id)?])
        .await?;
    Ok(())
}

/// The page of `whose` strategy's versions in `org` that `request` asks for (`?from=&limit=`).
async fn history<T: DeserializeOwned>(
    call: &Call<'_>,
    org: &str,
    whose: Whose<'_>,
    request: &Request,
) -> Result<History<T>, Refusal> {
    let asked = http::page(request)?;
    let page = call
        .db
        .strategies()
        .page(org, whose, asked.from.as_deref(), asked.limit)
        .await?;
    let versions = page
        .versions
        .into_iter()
        .map(read)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(History {
        versions,
        next: page.next,
    })
}

/// A kept version, its document read as `T`. One that no longer reads (written by a build whose
/// strategy had a field this one dropped) is a 500 that says so, never a strategy read wrong.
fn read<T: DeserializeOwned>(kept: Kept) -> Result<Versioned<T>, Refusal> {
    let strategy = serde_json::from_str(&kept.body).map_err(Refusal::internal)?;
    Ok(Versioned {
        strategy,
        version: Some(kept.version),
    })
}
