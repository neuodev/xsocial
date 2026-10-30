//! The actions on the pull requests carrying out the org's issues (docs/pulls.md): each lives
//! once, here, on `AppState`; the window's commands (commands/pulls.rs) and the MCP tools
//! (mcp/pulls.rs) are thin wrappers over them. An `impl AppState` of its own, beside state.rs's,
//! as remote/pulls.rs holds their routes.
//!
//! A link or an unlink tells the window at once (`notify`), as the API also tells every desktop of
//! the org once it lands. An issue is named by its id or its number ("42").

use xsocial_core::pulls::{Linked, Links, Pulls};

use super::{AppState, Error, Topic};
use crate::remote::pulls::{PullFilter, PullNamed};

/// The most PRs a page of the picker holds, as the API allows.
pub const MAX_PULLS_PAGE: u32 = 50;

impl AppState {
    /// Up to `limit` (1 to [`MAX_PULLS_PAGE`]) PRs of the org's listed repositories that `filter`
    /// keeps, latest updated first, from GitHub's `cursor` on (the previous page's `next`).
    pub async fn search_pulls(
        &self,
        filter: &PullFilter,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<Pulls, Error> {
        let limit = limit.clamp(1, MAX_PULLS_PAGE);
        self.account
            .remote()?
            .search_pulls(filter, cursor, limit)
            .await
    }

    /// The issue `key`'s PRs, in the order they were linked, each as GitHub has it now; why GitHub
    /// couldn't be asked, if it couldn't, as `problem`.
    pub async fn issue_pulls(&self, key: &str) -> Result<Links, Error> {
        self.account
            .remote()?
            .issue_pulls(key)
            .await?
            .ok_or_else(no_such_issue)
    }

    /// Links the issue `key` to the PR `pull` names: its reference or address, or the org's
    /// repository and its number. The link, with the PR as GitHub has it.
    pub async fn link_pull(&self, key: &str, pull: &PullNamed) -> Result<Linked, Error> {
        let linked = self.account.remote()?.link_pull(key, pull).await?;
        (self.notify)(&[Topic::Issues]);
        Ok(linked)
    }

    /// Unlinks PR `number` of the org's repository `repository` (its id) from the issue `key`;
    /// whether it was linked.
    pub async fn unlink_pull(
        &self,
        key: &str,
        repository: &str,
        number: u32,
    ) -> Result<bool, Error> {
        let unlinked = self
            .account
            .remote()?
            .unlink_pull(key, repository, number)
            .await?;
        if unlinked {
            (self.notify)(&[Topic::Issues]);
        }
        Ok(unlinked)
    }
}

/// What is said of an issue key naming none, as state/issues.rs says it.
fn no_such_issue() -> Error {
    Error("no such issue".to_string())
}
