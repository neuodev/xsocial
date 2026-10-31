//! Reading the org's diffs (docs/pulls.md, §4): any member reads any of them, once in the org.
//!
//! ```text
//! GET /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs   { "diffs": [ … ] }, newest first
//! GET /v1/orgs/<org>/diffs/<id>                                the diff
//! GET /v1/orgs/<org>/diffs/<id>/files                          its snapshot: { "files", "truncated" }
//! ```

use worker::{Headers, Request, Response};
use xsocial_core::diffs::{Diff, Diffs, Status};

use super::snapshot::snapshot_key;
use crate::Call;
use crate::http::{self, Refusal};
use crate::orgs;
use crate::repositories::found;

/// `GET /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs`: the PR's latest diffs, newest
/// first: the one under way, if one is, then those before it. A 404 for no such repository.
pub async fn of_pull(
    org: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repository = found(call, org, repository).await?;
    let number: u32 = number.parse().map_err(|_| Refusal::not_found())?;
    let diffs = call.db.diffs().of_pull(org, &repository.id, number).await?;
    Ok(http::json(200, &Diffs { diffs })?)
}

/// `GET /v1/orgs/<org>/diffs/<id>`: one diff, where it stands, who builds it, and once built its
/// groups. A 404 for no such diff.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let diff = found_diff(call, org, id).await?;
    Ok(http::json(200, &diff)?)
}

/// `GET /v1/orgs/<org>/diffs/<id>/files`: the diff's snapshot, as kept when it started, handed on
/// as it is stored, never read and written again (a large PR's runs to megabytes). A 404 for no
/// such diff; a 410 for one superseded, whose snapshot went as a member started over.
pub async fn files(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let diff = found_diff(call, org, id).await?;
    if diff.status == Status::Superseded {
        return Err(Refusal::new(
            410,
            "A member started over on this pull request: read its newer diff's files.",
        ));
    }

    // Kept before its row was made: its absence is ours to fix, never the member's.
    let object = call
        .files
        .get(snapshot_key(org, &diff.id))
        .execute()
        .await?
        .ok_or_else(|| Refusal::internal(format!("diff {} has no snapshot", diff.id)))?;
    let bytes = match object.body() {
        Some(body) => body.bytes().await?,
        None => Vec::new(),
    };
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    Ok(Response::from_bytes(bytes)?.with_headers(headers))
}

/// `org`'s diff `id`; a 404 when it has none so.
pub(super) async fn found_diff(call: &Call<'_>, org: &str, id: &str) -> Result<Diff, Refusal> {
    call.db
        .diffs()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}
