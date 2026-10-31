//! A repository's file at one commit (docs/pulls.md, §6.3), for a pull request's page to draw
//! what a patch can't show: an SVG as the picture it is, before the change (at the base) and
//! after it (at the head), whether or not the pull request was prepared for review. The API reads
//! it from GitHub with the org's token; at one commit it never changes, so the desktop may keep
//! it as long as it likes.
//!
//! ```text
//! GET /v1/orgs/<org>/repositories/<id>/contents?path=web/logo.svg&ref=1d5fe91   { "text": "<svg …>" }
//! ```
//!
//! A commit without the file (an added file's base, a removed file's head) answers
//! `{ "text": null }`. Any member reads any of the org's repositories' files, as the agent's
//! GitHub queries already may (src/github.rs).

use worker::{Request, Response};
use xsocial_core::diffs::Content;

use super::github::{Unreadable, contents_path, is_commit, read_contents};
use crate::Call;
use crate::github::get;
use crate::http::{self, Refusal};
use crate::orgs;
use crate::repositories::found;

/// `GET /v1/orgs/<org>/repositories/<id>/contents?path=<path>&ref=<sha>`: the file at `path` at
/// commit `ref`, as text, or none where the commit has no such file. A 400 for no `path`, or a
/// `ref` that isn't a commit's SHA; a 404 for no such repository; a 413 for a file over GitHub's
/// 1 MB; a 415 for one that isn't text (an image, a binary, a folder); a 409 while the org has
/// no token; a 502 when GitHub refused.
pub async fn content(
    org: &str,
    repository: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let repository = found(call, org, repository).await?;

    // The file and the commit, a SHA only, so neither a branch nor anything else is asked.
    let path = http::query(request, "path")?
        .filter(|path| !path.is_empty())
        .ok_or_else(|| Refusal::bad_request("Say which file to read: `path`."))?;
    let commit = http::query(request, "ref")?
        .filter(|commit| is_commit(commit))
        .ok_or_else(|| Refusal::bad_request("Say which commit to read it at: `ref`, its SHA."))?;

    // GitHub's answer: nothing there means the commit has no such file.
    let at = contents_path(&repository.owner, &repository.name, &path, &commit);
    let text = match get(call, org, &at).await? {
        Some(answer) => Some(readable(&path, &answer)?),
        None => None,
    };
    Ok(http::json(200, &Content { text })?)
}

/// The text of the file at `path` from GitHub's answer for it, or why it can't be shown.
fn readable(path: &str, answer: &serde_json::Value) -> Result<String, Refusal> {
    read_contents(answer).map_err(|why| match why {
        Unreadable::TooLarge => {
            Refusal::new(413, format!("`{path}` is over 1 MB: too large to show."))
        }
        Unreadable::NotText => {
            Refusal::new(415, format!("`{path}` isn't text, so it can't be shown."))
        }
    })
}
