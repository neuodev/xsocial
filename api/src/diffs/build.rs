//! Building a diff (docs/pulls.md, §5): a desktop of the member who started it leases it, says
//! it still builds it every 30 seconds, and answers it, Claude's groups checked and put in order,
//! or says why it couldn't. Every write after the lease carries it, the fencing token: it lands
//! only while the diff is still being built under that very lease (models/diffs.rs, `HELD`), so
//! a desktop that lost it (its lease ran out and another took over, or a member started over)
//! is refused a 409 saying why, and drops its work.
//!
//! ```text
//! POST /v1/orgs/<org>/diffs/lease          { "device": "Ahmed's MacBook" }  → 200 { lease, until, diff } or 204
//! POST /v1/orgs/<org>/diffs/<id>/lease     { "lease" }                      → 200 { until }
//! POST /v1/orgs/<org>/diffs/<id>/answer    { "lease", "groups": [ … ] }     → 200 the diff, built
//! POST /v1/orgs/<org>/diffs/<id>/fail      { "lease", "error" }             → 200 the diff, failed
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::diffs::{Diff, Group, LEASE_MS, Leased, check, fenced, ordered};

use super::read::found_diff;
use super::snapshot::snapshot_paths;
use crate::Call;
use crate::http::{self, Refusal};
use crate::orgs::{self, Entered};
use crate::random;

/// The longest name of a device a diff is built on, in characters, as the table keeps it.
const MAX_DEVICE: usize = 100;

/// The longest error a failed diff keeps, in characters, as the table keeps it.
const MAX_ERROR: usize = 2000;

/// `POST /v1/orgs/<org>/diffs/lease`: the device asking, named as members see it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asking {
    device: String,
}

/// `POST /v1/orgs/<org>/diffs/<id>/lease`: the lease the desktop holds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Holding {
    lease: String,
}

/// The heartbeat's answer: until when the desktop holds the diff now.
#[derive(Serialize)]
struct Until {
    until: i64,
}

/// `POST /v1/orgs/<org>/diffs/<id>/answer`: Claude's groups, under the lease.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    lease: String,
    groups: Vec<Group>,
}

/// `POST /v1/orgs/<org>/diffs/<id>/fail`: why it couldn't be built, under the lease.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    lease: String,
    error: String,
}

/// `POST /v1/orgs/<org>/diffs/lease`: leases the oldest diff the user started that a desktop may
/// build, to the desktop asking: 200 with the lease, until when, and the diff; 204 when none
/// waits. Those left stuck fail first (models/diffs.rs, `lease`).
pub async fn lease(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Asking = http::body(request).await?;
    let device = device(&body.device)?;
    let lease = random::id()?;
    let claimed = call
        .db
        .diffs()
        .lease(org, &entered.user, (&lease, &device), call.now)
        .await?;

    // None leased: a change only when stuck ones failed, for their pages to say so.
    let Some(id) = claimed.id else {
        return http::unchanged_if(claimed.failed == 0, http::done()?);
    };
    let diff = found_diff(call, org, &id).await?;
    let leased = Leased {
        lease,
        until: call.now + LEASE_MS,
        diff,
    };
    Ok(http::json(200, &leased)?)
}

/// `POST /v1/orgs/<org>/diffs/<id>/lease`: the heartbeat of the desktop building the diff, held
/// [`LEASE_MS`] longer: 200 with until when. Nothing anyone sees changes, so no desktop is told.
/// A 409 when it no longer holds it.
///
///   heard at 14:01:30 → { "until": 14:03:30 }
pub async fn renew(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Holding = http::body(request).await?;
    own(call, &entered, org, id).await?;
    if !call
        .db
        .diffs()
        .renew(org, id, &body.lease, call.now)
        .await?
    {
        return Err(refused(call, org, id).await);
    }
    let until = Until {
        until: call.now + LEASE_MS,
    };
    http::unchanged_if(true, http::json(200, &until)?)
}

/// `POST /v1/orgs/<org>/diffs/<id>/answer`: Claude's groups for the diff, from the desktop
/// building it, checked against its layers and files (core's `check`; a 400 says the first
/// problem, for Claude to be asked again with it), kept in the layers' order (core's `ordered`),
/// the diff built and its lease let go: 200 with it. A 409 when the lease no longer holds.
pub async fn answer(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Answer = http::body(request).await?;
    let diff = own(call, &entered, org, id).await?;

    // Held before its snapshot is read, which a desktop that lost the diff needn't cost.
    if !call.db.diffs().holds(org, id, &body.lease).await? {
        return Err(refused(call, org, id).await);
    }
    let paths = snapshot_paths(call, org, id).await?;
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    if let Some(problem) = check(&body.groups, &diff.layers, &paths) {
        return Err(Refusal::bad_request(problem));
    }

    // Kept in order; the statement checks the lease again as it lands.
    let groups = ordered(body.groups, &diff.layers);
    if !call
        .db
        .diffs()
        .built(org, id, &body.lease, &groups, call.now)
        .await?
    {
        return Err(refused(call, org, id).await);
    }
    respond(call, org, id).await
}

/// `POST /v1/orgs/<org>/diffs/<id>/fail`: why the diff couldn't be built, from the desktop
/// building it, trimmed to [`MAX_ERROR`] characters; the diff failed and its lease let go: 200
/// with it. A 400 for no reason; a 409 when the lease no longer holds.
pub async fn fail(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Failure = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let error = body.error.trim();
    if error.is_empty() {
        return Err(Refusal::bad_request("Say why the diff couldn't be built."));
    }
    let error: String = error.chars().take(MAX_ERROR).collect();
    if !call
        .db
        .diffs()
        .fail(org, id, &body.lease, &error, call.now)
        .await?
    {
        return Err(refused(call, org, id).await);
    }
    respond(call, org, id).await
}

// --- What the routes share ------------------------------------------------------------------

/// The device's name as kept: trimmed, at most [`MAX_DEVICE`] characters; a 400 when blank.
///
///   "  Ahmed's MacBook " → "Ahmed's MacBook"
fn device(name: &str) -> Result<String, Refusal> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refusal::bad_request(
            "Name the device building the diff, as members will see it.",
        ));
    }
    Ok(name.chars().take(MAX_DEVICE).collect())
}

/// The org's diff `id`, started by the user: only their desktops build it. A 404 for no such
/// diff, a 403 for another member's.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Diff, Refusal> {
    let diff = found_diff(call, org, id).await?;
    if diff.started_by != entered.user {
        return Err(Refusal::new(403, "This diff is another member's to build."));
    }
    Ok(diff)
}

/// The 409 for a write under a lease that no longer holds, saying why from where the diff stands
/// now (core's `fenced`: "A member started over on this pull request: …"); a 404 when it is gone
/// (its repository removed), a 500 when it can't be read.
async fn refused(call: &Call<'_>, org: &str, id: &str) -> Refusal {
    match found_diff(call, org, id).await {
        Ok(diff) => Refusal::new(409, fenced(&diff)),
        Err(refusal) => refusal,
    }
}

/// The diff as it stands now, 200.
async fn respond(call: &Call<'_>, org: &str, id: &str) -> Result<Response, Refusal> {
    let diff = found_diff(call, org, id).await?;
    Ok(http::json(200, &diff)?)
}
