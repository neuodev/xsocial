//! The MCP tools on the pull requests carrying out the org's issues, and their diffs
//! (docs/pulls.md, §6.4): one tool per `AppState` action (state/pulls.rs, state/diffs.rs), as the
//! window's commands are (commands/pulls.rs), so Claude can link an issue to its PRs, and start
//! and read their diffs, as the user does. A table of tools of its own, `pulls_router()`, which
//! mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::diffs::{Content, Diff, Diffs, PullFiles, Snapshot, Viewed};
use xsocial_core::pulls::{Linked, Links, Pulls};

use super::{Removed, Server, message};
use crate::differ::progress::Progress;
use crate::remote::pulls::{PullFilter, PullNamed};
use crate::state::diffs::with_patches;

/// How many PRs a page holds when Claude asks for none.
const PULLS_PAGE: u32 = 20;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchArgs {
    /// Which PRs; every PR of every listed repository when left out.
    #[serde(default)]
    pub filter: PullFilter,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many PRs, 1 to 50; 20 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// The PR: its `url` ("acme/app#118", or its address on github.com), or the `repositoryId`
    /// and `number` search_pull_requests gave it.
    pub pull: PullNamed,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnlinkArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// The repository the PR is on, its id as list_issue_pull_requests gives it.
    pub repository_id: String,
    /// The PR's number: 118 for acme/app#118.
    pub number: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PullArgs {
    /// The repository the PR is on, its id as search_pull_requests gives it.
    pub repository_id: String,
    /// The PR's number: 118 for acme/app#118.
    pub number: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiffArgs {
    /// The diff's id, as list_pull_request_diffs gives it.
    pub diff: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiffFilesArgs {
    /// The diff's id, as list_pull_request_diffs gives it.
    pub diff: String,
    /// The files whose patches to read, by path, at most 20; none to list every file without one.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarkArgs {
    /// The diff's id, as list_pull_request_diffs gives it.
    pub diff: String,
    /// The files to mark, by path, as read_diff_files lists them: every file of a folder to
    /// mark the folder.
    pub paths: Vec<String>,
    /// True to mark them viewed, false to unmark them.
    pub viewed: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileArgs {
    /// The repository, its id as list_repositories gives it.
    pub repository_id: String,
    /// The file's path in it: "web/logo.svg".
    pub path: String,
    /// The commit to read it at, its SHA: a PR's `baseSha` for before its change, its `headSha`
    /// for after.
    pub commit: String,
}

/// How far the diff this desktop builds is, as an object (MCP's answers are objects):
/// `{ "progress": { "diff", "step", "read", "patches" } }`, or `{ "progress": null }`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Building {
    pub progress: Option<Progress>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PullFilesArgs {
    /// The repository the PR is on, its id as search_pull_requests gives it.
    pub repository_id: String,
    /// The PR's number: 118 for acme/app#118.
    pub number: u32,
    /// The files whose patches to read, by path, at most 20; none to list every file without one.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[tool_router(router = pulls_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the pull requests of the org's GitHub repositories (those list_repositories gives), latest updated first, as GitHub has them now: each with its repository (`repositoryId`, `owner`, `name`), `number`, `title`, `state` (open, draft, merged, closed), `url`, `author`, its branches (`headRef` into `baseRef`), `headSha`, its size (`additions`, `deletions`, `changedFiles`) and when it was made and last updated. Keep to the PRs holding the words of `search` (GitHub's search), or to one repository (`repositoryId`). Page with `cursor` set to the previous page's `next` (null after the last page). Use it to find the PR to link to an issue."
    )]
    async fn search_pull_requests(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<Json<Pulls>, String> {
        let limit = args.limit.unwrap_or(PULLS_PAGE);
        let page = self
            .state
            .search_pulls(&args.filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "The pull requests carrying out an issue (by its id or its number, \"42\" for #42), in the order they were linked: each with its repository (`repositoryId`, `owner`, `name`), `number`, who linked it and when, and `pull`, the PR as GitHub has it now (as search_pull_requests gives it), or null when GitHub can't see it. When GitHub couldn't be asked at all (no token, a refusal), `problem` says why and every `pull` is null."
    )]
    async fn list_issue_pull_requests(
        &self,
        Parameters(args): Parameters<IssueArgs>,
    ) -> Result<Json<Links>, String> {
        let links = self.state.issue_pulls(&args.issue).await.map_err(message)?;
        Ok(Json(links))
    }

    #[tool(
        description = "Links an issue (by its id or its number) to a pull request carrying it out, on one of the org's repositories: by its `url` (\"acme/app#118\", or its address on github.com), or by the `repositoryId` and `number` search_pull_requests gave it. GitHub must have the PR; an issue links to at most 20. Returns the link, with the PR."
    )]
    async fn link_pull_request(
        &self,
        Parameters(args): Parameters<LinkArgs>,
    ) -> Result<Json<Linked>, String> {
        let linked = self
            .state
            .link_pull(&args.issue, &args.pull)
            .await
            .map_err(message)?;
        Ok(Json(linked))
    }

    #[tool(
        description = "Unlinks a pull request from an issue (by its id or its number), named by its `repositoryId` and `number` as list_issue_pull_requests gives them; the PR itself is untouched on GitHub. Only when the user asks."
    )]
    async fn unlink_pull_request(
        &self,
        Parameters(args): Parameters<UnlinkArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .unlink_pull(&args.issue, &args.repository_id, args.number)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Starts building a pull request's changed files in the order to read them (a diff), by its `repositoryId` and `number`: at its head commit now, its files placed in the repository's layers (list_repository_layers), one of the user's desktops then has Claude order them and say why each changed. A diff already under way on the PR is superseded, its build stopped: only when the user asks, and after they confirm starting over. Returns the diff, waiting."
    )]
    async fn start_pull_request_diff(
        &self,
        Parameters(args): Parameters<PullArgs>,
    ) -> Result<Json<Diff>, String> {
        let diff = self
            .state
            .start_diff(&args.repository_id, args.number)
            .await
            .map_err(message)?;
        Ok(Json(diff))
    }

    #[tool(
        description = "A pull request's latest diffs (by its `repositoryId` and `number`), newest first: each its `id`, the commits it read (`headSha` into `baseSha`), its `status` (waiting, building, built, failed, superseded), who started it (`startedBy`), the device building it (`leasedOn`) and until when (`leaseUntil`), the repository's `layers` it copied, and once built its `groups`: each layer's files (by its id; null for Other, last) in the order to read them, each with why it changed. Tests are left out of the groups. A diff whose `headSha` isn't the PR's now is outdated."
    )]
    async fn list_pull_request_diffs(
        &self,
        Parameters(args): Parameters<PullArgs>,
    ) -> Result<Json<Diffs>, String> {
        let diffs = self
            .state
            .pull_diffs(&args.repository_id, args.number)
            .await
            .map_err(message)?;
        Ok(Json(diffs))
    }

    #[tool(
        description = "One diff, by its id, as list_pull_request_diffs gives each: where it stands, who builds it, its layers and, once built, its groups of files with why each changed."
    )]
    async fn read_diff(
        &self,
        Parameters(args): Parameters<DiffArgs>,
    ) -> Result<Json<Diff>, String> {
        let diff = self.state.diff(&args.diff).await.map_err(message)?;
        Ok(Json(diff))
    }

    #[tool(
        description = "A diff's changed files, as GitHub listed them when it started: each its `path`, `status` (added, modified, removed, renamed), `additions`, `deletions` and `previous` path when renamed; `truncated` when GitHub listed only the first 3,000. Each file's `patch` (its unified diff) only for the `paths` asked for, at most 20 at a time: list the files first, then read the patches needed. Not for a superseded diff."
    )]
    async fn read_diff_files(
        &self,
        Parameters(args): Parameters<DiffFilesArgs>,
    ) -> Result<Json<Snapshot>, String> {
        let snapshot = self.state.diff_files(&args.diff).await.map_err(message)?;
        Ok(Json(with_patches(snapshot, &args.paths)))
    }

    #[tool(
        description = "The files of a diff (by its id) the user marked viewed, as they check them on the pull request's page: `paths`, in the diff's order. A file stays viewed across starting over until its change changes (a push), then reads unviewed again. Each member's own."
    )]
    async fn list_viewed_diff_files(
        &self,
        Parameters(args): Parameters<DiffArgs>,
    ) -> Result<Json<Viewed>, String> {
        let viewed = self.state.diff_views(&args.diff).await.map_err(message)?;
        Ok(Json(viewed))
    }

    #[tool(
        description = "Marks files of a diff (by its id and their `paths`) viewed for the user, or unmarks them (`viewed` false), as they check them on the pull request's page; a folder is every file in it. Only when the user asks. Returns what reads viewed after."
    )]
    async fn mark_diff_files_viewed(
        &self,
        Parameters(args): Parameters<MarkArgs>,
    ) -> Result<Json<Viewed>, String> {
        let viewed = self
            .state
            .mark_diff_views(&args.diff, &args.paths, args.viewed)
            .await
            .map_err(message)?;
        Ok(Json(viewed))
    }

    #[tool(
        description = "A file of one of the org's repositories (by its `repositoryId` and `path`) whole, at a `commit` (its SHA): a PR's `baseSha` for before its change, its `headSha` for after. `text`, null where the commit has no such file (an added file's base, a removed file's head). For when a patch isn't enough to say why a file changed. Refused for a file over 1 MB or not text."
    )]
    async fn read_repository_file(
        &self,
        Parameters(args): Parameters<FileArgs>,
    ) -> Result<Json<Content>, String> {
        let content = self
            .state
            .repository_content(&args.repository_id, &args.path, &args.commit)
            .await
            .map_err(message)?;
        Ok(Json(content))
    }

    #[tool(
        description = "How far the diff this desktop is preparing for review is, as Claude works on it: its `diff` id, the `step` under way (\"Ordering the files\", \"Placing files 2 of 3\", \"Ordering Schema\") and how many of its `patches` Claude has `read`. `progress` is null while this desktop prepares none; another desktop's is known only by who builds it (list_pull_request_diffs)."
    )]
    async fn read_diff_progress(&self) -> Result<Json<Building>, String> {
        Ok(Json(Building {
            progress: self.state.diff_progress(),
        }))
    }

    #[tool(
        description = "A pull request's changed files (by its `repositoryId` and `number`) as GitHub lists them now, in GitHub's order, before any diff orders them: the commits read (`headSha` into `baseSha`), then each file's `path`, `status`, `additions`, `deletions` and `previous` path when renamed; `truncated` past 3,000. Each file's `patch` only for the `paths` asked for, at most 20 at a time."
    )]
    async fn list_pull_request_files(
        &self,
        Parameters(args): Parameters<PullFilesArgs>,
    ) -> Result<Json<PullFiles>, String> {
        let pull = self
            .state
            .pull_files(&args.repository_id, args.number)
            .await
            .map_err(message)?;

        // Only the patches asked for, as a diff's files are read (state/diffs.rs).
        let snapshot = Snapshot {
            files: pull.files,
            truncated: pull.truncated,
        };
        let read = with_patches(snapshot, &args.paths);
        Ok(Json(PullFiles {
            files: read.files,
            truncated: read.truncated,
            ..pull
        }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_a_pull_request_to_link_by_its_url_or_its_ids() {
        let read = |args| serde_json::from_value::<LinkArgs>(args);

        let by_url = read(json!({ "issue": "42", "pull": { "url": "acme/app#118" } })).unwrap();
        let by_ids =
            read(json!({ "issue": "42", "pull": { "repositoryId": "r", "number": 118 } })).unwrap();

        assert_eq!(by_url.pull.url.as_deref(), Some("acme/app#118"));
        assert_eq!(by_ids.pull.number, Some(118));
        assert!(
            read(json!({ "issue": "42", "url": "acme/app#118" })).is_err(),
            "in `pull`"
        );
    }

    #[test]
    fn lists_a_diffs_files_without_patches_unless_asked() {
        let read = |args| serde_json::from_value::<DiffFilesArgs>(args);

        let listed = read(json!({ "diff": "d1" })).unwrap();
        let asked = read(json!({ "diff": "d1", "paths": ["api/src/lib.rs"] })).unwrap();

        assert!(listed.paths.is_empty());
        assert_eq!(asked.paths, ["api/src/lib.rs"]);
        assert!(read(json!({ "id": "d1" })).is_err(), "by `diff`");
    }

    #[test]
    fn searches_every_pull_request_when_given_nothing() {
        let args = serde_json::from_value::<SearchArgs>(json!({})).unwrap();

        assert_eq!(args.filter, PullFilter::default());
        assert_eq!((args.cursor, args.limit), (None, None));
    }
}
