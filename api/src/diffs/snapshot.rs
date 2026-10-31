//! Where a diff's snapshot (core's `diffs::Snapshot`: the files GitHub listed when it started) is
//! kept in R2, as knowledge files are (src/knowledge.rs): written once as it starts (start.rs),
//! read by its desktop and the window (read.rs), its paths read to check the answer built from it
//! (build.rs), and removed once no one reads it: with its repository (src/repositories.rs), or
//! as a member starts over, superseding it (start.rs).

use serde::Deserialize;
use xsocial_core::diffs::{File, Snapshot};

use crate::Call;
use crate::http::Refusal;

/// Where a diff's snapshot is in R2: `orgs/<org>/diffs/<id>.json`.
pub fn snapshot_key(org: &str, id: &str) -> String {
    format!("orgs/{org}/diffs/{id}.json")
}

/// Removes the snapshots of `org`'s diffs `ids` from R2; one already gone is no error.
pub async fn remove_snapshots(call: &Call<'_>, org: &str, ids: &[String]) -> worker::Result<()> {
    for id in ids {
        call.files.delete(snapshot_key(org, id)).await?;
    }
    Ok(())
}

/// A snapshot read for its paths alone: each file's patch skipped as it is read, never kept (a
/// large PR's run to megabytes).
#[derive(Deserialize)]
struct Paths {
    files: Vec<Path>,
}

#[derive(Deserialize)]
struct Path {
    path: String,
}

/// `org`'s diff `id`'s changed files whole, their patches with them, in GitHub's order. Kept
/// before the diff's row was made, so its absence is ours to fix: a 500.
pub async fn snapshot_files(call: &Call<'_>, org: &str, id: &str) -> Result<Vec<File>, Refusal> {
    let text = snapshot_text(call, org, id).await?;
    let read: Snapshot = serde_json::from_str(&text)
        .map_err(|error| Refusal::internal(format!("diff {id}'s snapshot: {error}")))?;
    Ok(read.files)
}

/// `org`'s diff `id`'s snapshot as R2 keeps it, as text.
async fn snapshot_text(call: &Call<'_>, org: &str, id: &str) -> Result<String, Refusal> {
    let object = call
        .files
        .get(snapshot_key(org, id))
        .execute()
        .await?
        .ok_or_else(|| Refusal::internal(format!("diff {id} has no snapshot")))?;
    match object.body() {
        Some(body) => Ok(body.text().await?),
        None => Ok(String::new()),
    }
}

/// The paths of `org`'s diff `id`'s changed files, in GitHub's order:
/// `["api/migrations/0047_diffs.sql", "desktop/src/page.tsx", "api/tests/diffs.rs"]`. Kept
/// before the diff's row was made, so its absence is ours to fix: a 500.
pub async fn snapshot_paths(call: &Call<'_>, org: &str, id: &str) -> Result<Vec<String>, Refusal> {
    let text = snapshot_text(call, org, id).await?;
    let read: Paths = serde_json::from_str(&text)
        .map_err(|error| Refusal::internal(format!("diff {id}'s snapshot: {error}")))?;
    Ok(read.files.into_iter().map(|file| file.path).collect())
}
