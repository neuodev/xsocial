//! Where a diff's snapshot (core's `diffs::Snapshot`: the files GitHub listed when it started) is
//! kept in R2, as knowledge files are (src/knowledge.rs): written once as it starts (start.rs),
//! read by its desktop and the window (read.rs), removed with its repository
//! (src/repositories.rs).

/// Where a diff's snapshot is in R2: `orgs/<org>/diffs/<id>.json`.
pub fn snapshot_key(org: &str, id: &str) -> String {
    format!("orgs/{org}/diffs/{id}.json")
}
