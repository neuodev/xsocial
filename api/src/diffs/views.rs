//! The files of a diff a member marked viewed (docs/pulls.md, §6.3), as Zed and GitHub let one:
//! each member's own, kept by the pull request (models/viewed.rs), so a file stays viewed across
//! starting over, until its change changes (a push): each mark keeps the hash of the change it
//! saw ([`fingerprint`]), and a file reads viewed only while the diff's change is that one.
//!
//! ```text
//! GET /v1/orgs/<org>/diffs/<id>/views                                 { "paths": [ … ] }
//! PUT /v1/orgs/<org>/diffs/<id>/views  { "paths": [ … ], "viewed": true }  → { "paths": [ … ] }
//! ```
//!
//! Marking is the member's alone, so the org's desktops aren't told of it.

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::diffs::{Diff, File, MAX_FILES, Status, Viewed};

use super::read::found_diff;
use super::snapshot::snapshot_files;
use crate::Call;
use crate::http::{self, Refusal};
use crate::models::viewed::Mark;
use crate::{orgs, secrets};

/// `PUT /v1/orgs/<org>/diffs/<id>/views`: the files to mark, or unmark, by path.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Marking {
    paths: Vec<String>,
    viewed: bool,
}

/// `GET /v1/orgs/<org>/diffs/<id>/views`: the diff's files the user marked viewed, whose change
/// is still the one they saw, in the diff's order. A 404 for no such diff; a 410 for one
/// superseded, whose files went.
pub async fn of_diff(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let diff = kept(call, org, id).await?;
    let files = snapshot_files(call, org, id).await?;
    let viewed = viewed(call, org, (&diff, &files), &entered.user).await?;
    Ok(http::json(200, &viewed)?)
}

/// `PUT /v1/orgs/<org>/diffs/<id>/views`: marks the diff's files at `paths` viewed by the user,
/// each with the hash of its change now, or unmarks them: what reads viewed after. A 400 for a
/// path the diff doesn't hold; a 404 for no such diff; a 410 for one superseded.
pub async fn mark(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Marking = http::body(request).await?;
    if body.paths.len() > MAX_FILES {
        return Err(Refusal::bad_request("Mark at most 3,000 files at once."));
    }
    let diff = kept(call, org, id).await?;
    let files = snapshot_files(call, org, id).await?;

    // Each path one of the diff's files, marked with its change's hash.
    let marks = body
        .paths
        .iter()
        .map(|path| {
            let file = files
                .iter()
                .find(|file| file.path == *path)
                .ok_or_else(|| {
                    Refusal::bad_request(format!("`{path}` isn't one of this diff's files."))
                })?;
            Ok(Mark {
                path: path.clone(),
                change: fingerprint(file),
            })
        })
        .collect::<Result<Vec<Mark>, Refusal>>()?;

    let pull = (diff.repository_id.as_str(), diff.number);
    let views = call.db.viewed();
    if body.viewed {
        views
            .mark(org, pull, &entered.user, (&marks, call.now))
            .await?;
    } else {
        views.unmark(org, pull, &entered.user, &body.paths).await?;
    }
    let viewed = viewed(call, org, (&diff, &files), &entered.user).await?;
    http::unchanged_if(true, http::json(200, &viewed)?)
}

/// `org`'s diff `id`, while its files are kept: a 404 for none, a 410 for one superseded.
async fn kept(call: &Call<'_>, org: &str, id: &str) -> Result<Diff, Refusal> {
    let diff = found_diff(call, org, id).await?;
    if diff.status == Status::Superseded {
        return Err(Refusal::new(
            410,
            "A member started over on this pull request: mark its newer diff's files.",
        ));
    }
    Ok(diff)
}

/// The diff's `files` `member` marked viewed on its pull request whose change is still the one
/// marked, in the diff's order.
async fn viewed(
    call: &Call<'_>,
    org: &str,
    (diff, files): (&Diff, &[File]),
    member: &str,
) -> Result<Viewed, Refusal> {
    let pull = (diff.repository_id.as_str(), diff.number);
    let marks = call.db.viewed().of(org, pull, member).await?;
    Ok(Viewed {
        paths: still_viewed(files, &marks),
    })
}

/// The paths of `files` that `marks` mark with their change now, in the order of `files`.
///
/// | file      | marked with      | viewed |
/// | --------- | ---------------- | ------ |
/// | a.rs      | its change now   | yes    |
/// | b.rs      | an older change  | no     |
/// | c.rs      | not marked       | no     |
fn still_viewed(files: &[File], marks: &[Mark]) -> Vec<String> {
    files
        .iter()
        .filter(|file| {
            marks
                .iter()
                .any(|mark| mark.path == file.path && mark.change == fingerprint(file))
        })
        .map(|file| file.path.clone())
        .collect()
}

/// What a file's change was, as a SHA-256 in hex: of its patch, or, for a file GitHub gives
/// none (binary, or too large), of how it changed and by how many lines, the most known of it.
///
///   patch "@@ -1 +1 @@\n-a\n+b"        → sha256("@@ -1 +1 @@\n-a\n+b")
///   no patch, modified, +0 −0           → sha256("modified +0 -0")
fn fingerprint(file: &File) -> String {
    match &file.patch {
        Some(patch) => secrets::hash(patch),
        None => secrets::hash(&format!(
            "{} +{} -{}",
            file.status, file.additions, file.deletions
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, patch: Option<&str>) -> File {
        File {
            path: path.to_string(),
            status: "modified".to_string(),
            additions: 1,
            deletions: 1,
            patch: patch.map(str::to_string),
            previous: None,
        }
    }

    #[test]
    fn reads_a_file_viewed_only_while_its_change_is_the_one_marked() {
        let files = [
            file("a.rs", Some("@@ a")),
            file("b.rs", Some("@@ b, pushed again")),
            file("c.rs", Some("@@ c")),
        ];
        let marks = [
            Mark {
                path: "b.rs".to_string(),
                change: secrets::hash("@@ b"),
            },
            Mark {
                path: "a.rs".to_string(),
                change: fingerprint(&files[0]),
            },
        ];

        assert_eq!(still_viewed(&files, &marks), ["a.rs"]);
    }

    #[test]
    fn fingerprints_a_file_without_a_patch_by_how_it_changed() {
        let binary = file("logo.png", None);

        assert_eq!(fingerprint(&binary), secrets::hash("modified +1 -1"));
        assert_ne!(
            fingerprint(&binary),
            fingerprint(&file("logo.png", Some("")))
        );
    }
}
