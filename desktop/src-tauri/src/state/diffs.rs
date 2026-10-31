//! The actions on a pull request's diffs (docs/pulls.md): starting one, reading a PR's, one, and
//! its files. Each lives once, here, on `AppState`; the window's commands (commands/pulls.rs) and
//! the MCP tools (mcp/pulls.rs) are thin wrappers over them. An `impl AppState` of its own,
//! beside state.rs's, as remote/diffs.rs holds their routes. Building one is the differ's
//! (differ.rs), never an action: only this member's desktops build what they started.
//!
//! Starting one tells the window and wakes this desktop's differ at once, as the API also tells
//! every desktop of the org once it lands, which wakes the differ of each.

use xsocial_core::diffs::{Content, Diff, Diffs, File, PullFiles, Snapshot, Viewed};

use super::{AppState, Error, Topic};
use crate::differ::progress::Progress;

/// The most patches one read of a diff's files gives Claude, so an answer never outgrows its
/// context: a large PR's run to megabytes.
pub const MAX_PATCHES: usize = 20;

impl AppState {
    /// Starts a diff of PR `number` of the org's repository `repository` (its id), at its head
    /// now: the diff, waiting for one of this member's desktops. One under way on the PR, if one
    /// is, is superseded, its desktop fenced: the window asks the member first.
    pub async fn start_diff(&self, repository: &str, number: u32) -> Result<Diff, Error> {
        let diff = self
            .account
            .remote()?
            .start_diff(repository, number)
            .await?;
        (self.notify)(&[Topic::Diffs]);
        (self.wake.differ)();
        Ok(diff)
    }

    /// The latest diffs of PR `number` of the org's repository `repository`, newest first.
    pub async fn pull_diffs(&self, repository: &str, number: u32) -> Result<Diffs, Error> {
        self.account
            .remote()?
            .pull_diffs(repository, number)
            .await?
            .ok_or_else(no_such_repository)
    }

    /// The org's diff `id`: where it stands, who builds it, its layers and, once built, its
    /// groups.
    pub async fn diff(&self, id: &str) -> Result<Diff, Error> {
        self.account
            .remote()?
            .diff(id)
            .await?
            .ok_or_else(no_such_diff)
    }

    /// The files diff `id` reads, as GitHub listed them when it started, each with its patch.
    pub async fn diff_files(&self, id: &str) -> Result<Snapshot, Error> {
        self.account
            .remote()?
            .diff_files(id)
            .await?
            .ok_or_else(no_such_diff)
    }

    /// The files of diff `id` the member marked viewed, whose change is still the one marked.
    pub async fn diff_views(&self, id: &str) -> Result<Viewed, Error> {
        self.account
            .remote()?
            .diff_views(id)
            .await?
            .ok_or_else(no_such_diff)
    }

    /// Marks the files of diff `id` at `paths` viewed by the member, or unmarks them (a folder's
    /// files, all at once): what reads viewed after. The member's own, so no one is told.
    pub async fn mark_diff_views(
        &self,
        id: &str,
        paths: &[String],
        viewed: bool,
    ) -> Result<Viewed, Error> {
        self.account
            .remote()?
            .mark_diff_views(id, paths, viewed)
            .await
    }

    /// The file at `path` of the org's repository `repository` at commit `commit` (its SHA): its
    /// text, none where the commit has no such file. A PR's page draws an SVG at its base and its
    /// head; Claude reads a file whole where its patch isn't enough.
    pub async fn repository_content(
        &self,
        repository: &str,
        path: &str,
        commit: &str,
    ) -> Result<Content, Error> {
        self.account
            .remote()?
            .repository_content(repository, path, commit)
            .await?
            .ok_or_else(no_such_repository)
    }

    /// The files of PR `number` of the org's repository `repository` as GitHub lists them now,
    /// before any diff orders them: what its page shows until it is prepared for review.
    pub async fn pull_files(&self, repository: &str, number: u32) -> Result<PullFiles, Error> {
        self.account
            .remote()?
            .pull_files(repository, number)
            .await?
            .ok_or_else(no_such_repository)
    }

    /// How far the diff this desktop builds is: its step and the patches Claude has read; none
    /// while it builds none (another desktop's build is known only by who builds it).
    pub fn diff_progress(&self) -> Option<Progress> {
        self.building
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

/// What is said of a repository id naming none of the org's.
fn no_such_repository() -> Error {
    Error("no such repository".to_string())
}

/// What is said of a diff id naming none.
fn no_such_diff() -> Error {
    Error("no such diff".to_string())
}

/// `snapshot` with only the patches of the files at `paths` (at most [`MAX_PATCHES`], the first
/// ones given), every other file listed without its patch: what Claude reads of a diff's files,
/// its paths first, then the patches it needs.
///
/// | paths                      | patches kept               |
/// | -------------------------- | -------------------------- |
/// | none                       | none: the files listed     |
/// | `["api/src/lib.rs"]`       | that file's                |
/// | 25 paths                   | the first 20's             |
pub fn with_patches(snapshot: Snapshot, paths: &[String]) -> Snapshot {
    let wanted = &paths[..paths.len().min(MAX_PATCHES)];
    let files = snapshot
        .files
        .into_iter()
        .map(|file| File {
            patch: file.patch.filter(|_| wanted.contains(&file.path)),
            ..file
        })
        .collect();
    Snapshot {
        files,
        truncated: snapshot.truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(paths: &[&str]) -> Snapshot {
        let files = paths
            .iter()
            .map(|path| File {
                path: path.to_string(),
                status: "modified".to_string(),
                additions: 1,
                deletions: 1,
                patch: Some(format!("@@ {path}")),
                previous: None,
            })
            .collect();
        Snapshot {
            files,
            truncated: false,
        }
    }

    fn patched(snapshot: &Snapshot) -> Vec<&str> {
        snapshot
            .files
            .iter()
            .filter(|file| file.patch.is_some())
            .map(|file| file.path.as_str())
            .collect()
    }

    #[test]
    fn keeps_only_the_patches_asked_for() {
        let files = snapshot(&["a.rs", "b.rs", "c.rs"]);

        let listed = with_patches(files.clone(), &[]);
        let one = with_patches(files, &["b.rs".to_string()]);

        assert_eq!(listed.files.len(), 3, "every file listed");
        assert!(patched(&listed).is_empty());
        assert_eq!(patched(&one), ["b.rs"]);
    }

    #[test]
    fn keeps_at_most_the_first_twenty_patches() {
        let paths: Vec<String> = (0..25).map(|n| format!("{n}.rs")).collect();
        let names: Vec<&str> = paths.iter().map(String::as_str).collect();

        let kept = with_patches(snapshot(&names), &paths);

        assert_eq!(patched(&kept).len(), MAX_PATCHES);
        assert!(!patched(&kept).contains(&"24.rs"));
    }
}
