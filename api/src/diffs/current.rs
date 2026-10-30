//! A pull request's changed files as GitHub lists them now (docs/pulls.md, §6.3), in GitHub's
//! order, before any diff orders them: what its page shows, as any diff viewer would, until a
//! member prepares it for review. Read as starting a diff reads them (start.rs, `read`): its head,
//! its files, its head again; nothing is kept and no desktop is told.
//!
//! ```text
//! GET /v1/orgs/<org>/repositories/<id>/pulls/<number>/files
//!   → { "headSha": "9f3c…", "baseSha": "1d5f…", "files": [ … ], "truncated": false }
//! ```

use worker::{Request, Response};
use xsocial_core::diffs::PullFiles;

use super::start::read;
use crate::Call;
use crate::http::{self, Refusal};
use crate::orgs;
use crate::repositories::found;

/// `GET /v1/orgs/<org>/repositories/<id>/pulls/<number>/files`: the PR's files now, with the
/// head and base commits they were read at, for any member. A 404 for no such repository or
/// number; a 400 for a PR GitHub doesn't have; a 409 while the org has no token, or when the PR's
/// head kept moving as its files were read; a 502 when GitHub refused.
pub async fn files(
    org: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repository = found(call, org, repository).await?;
    let number: u32 = number.parse().map_err(|_| Refusal::not_found())?;
    let (head_sha, base_sha, snapshot) = read(call, org, &repository, number).await?;
    let files = PullFiles {
        head_sha,
        base_sha,
        files: snapshot.files,
        truncated: snapshot.truncated,
    };
    Ok(http::json(200, &files)?)
}
