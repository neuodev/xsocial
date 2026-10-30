//! Starting a diff of a pull request (docs/pulls.md, §4): any member does, for one of the org's
//! repositories; one of their desktops then builds it (build.rs). The API reads the PR from GitHub with
//! the org's token: its head and base, its files a page at a time, then its head again, so the
//! snapshot is of one commit. It keeps the snapshot in R2, never changing, then starts the diff,
//! superseding the one under way on the same PR (models/diffs.rs, `start`).
//!
//! ```text
//! POST /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs   → 201 the diff, waiting
//! ```

use worker::{Request, Response};
use xsocial_core::diffs::{File, MAX_FILES, Snapshot};
use xsocial_core::github::Repository;

use super::github::{MAX_PAGES, PAGE, files_path, pull_path, read_files, read_pull};
use super::snapshot::{remove_snapshots, snapshot_key};
use crate::Call;
use crate::github::get;
use crate::http::{self, Refusal};
use crate::models::diffs::NewDiff;
use crate::repositories::found;
use crate::{orgs, random};

/// How many times the PR's files are read while its head keeps moving before giving up: once,
/// then once more.
const READS: usize = 2;

/// `POST /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs`: starts a diff of the PR at its
/// head now, its files kept, the repository's layers copied, for the member's desktops to build;
/// the diff, waiting. The one under way on the PR, if one is, is superseded. A 404 for no such
/// repository or number; a 400 for a PR GitHub doesn't have; a 409 while the org has no token, or
/// when the PR's head kept moving as its files were read; a 502 when GitHub refused.
pub async fn start(
    org: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let repository = found(call, org, repository).await?;
    let number: u32 = number.parse().map_err(|_| Refusal::not_found())?;

    // The PR at one commit, and the layers its files will be placed in, as they stand now.
    let (head, base, snapshot) = read(call, org, &repository, number).await?;
    let layers = call.db.layers().list(org, &repository.id).await?;

    // Its files kept first, so no desktop ever leases a diff without them; then the diff.
    let id = random::id()?;
    let bytes = serde_json::to_vec(&snapshot).map_err(Refusal::internal)?;
    call.files
        .put(snapshot_key(org, &id), bytes)
        .execute()
        .await?;
    let new = NewDiff {
        id: &id,
        repository: &repository.id,
        number,
        head: &head,
        base: &base,
        member: &entered.user,
        layers: &layers,
        files: snapshot.files.len(),
        truncated: snapshot.truncated,
    };
    let started = call.db.diffs().start(org, &new, call.now).await?;

    // The one it superseded is never built, so its snapshot is no longer read.
    remove_snapshots(call, org, &started.superseded).await?;
    Ok(http::json(201, &started.diff)?)
}

/// The PR's head and base commits, and its files at that head: read, then its head read again,
/// and all of it once more when the head moved meanwhile (a push while reading). A 409 when it
/// moved both times. Listing the PR's files before any diff reads them the same way (current.rs).
pub(super) async fn read(
    call: &Call<'_>,
    org: &str,
    repository: &Repository,
    number: u32,
) -> Result<(String, String, Snapshot), Refusal> {
    for _ in 0..READS {
        let (head, base) = commits(call, org, repository, number).await?;
        let snapshot = files(call, org, repository, number).await?;
        let (again, _) = commits(call, org, repository, number).await?;
        if again == head {
            return Ok((head, base, snapshot));
        }
    }
    Err(Refusal::new(
        409,
        format!(
            "{}/{}#{number} kept moving while its files were read: try again in a moment.",
            repository.owner, repository.name
        ),
    ))
}

/// The PR's head and base commits; a 400 when GitHub has no such PR the token can see.
async fn commits(
    call: &Call<'_>,
    org: &str,
    repository: &Repository,
    number: u32,
) -> Result<(String, String), Refusal> {
    let path = pull_path(&repository.owner, &repository.name, number);
    let answer = get(call, org, &path).await?.ok_or_else(|| {
        Refusal::bad_request(format!(
            "{}/{} has no pull request #{number} the org's GitHub token can see.",
            repository.owner, repository.name
        ))
    })?;
    read_pull(&answer)
        .ok_or_else(|| Refusal::new(502, "GitHub answered a pull request without its commits."))
}

/// The PR's files, a page of [`PAGE`] at a time until one comes short, at most [`MAX_PAGES`]:
/// whether GitHub listed its most ([`MAX_FILES`]) and stopped.
///
///   pages of 100, 100, 37 → 237 files; 30 pages of 100 → 3,000 files, truncated
async fn files(
    call: &Call<'_>,
    org: &str,
    repository: &Repository,
    number: u32,
) -> Result<Snapshot, Refusal> {
    let mut files: Vec<File> = Vec::new();
    for page in 1..=MAX_PAGES {
        let path = files_path(&repository.owner, &repository.name, number, page);
        let answer = get(call, org, &path)
            .await?
            .ok_or_else(|| Refusal::new(502, "GitHub lost the pull request's files."))?;
        let listed = read_files(&answer).map_err(|problem| Refusal::new(502, problem))?;
        let short = listed.len() < PAGE;
        files.extend(listed);
        if short {
            break;
        }
    }
    let truncated = files.len() >= MAX_FILES;
    Ok(Snapshot { files, truncated })
}
