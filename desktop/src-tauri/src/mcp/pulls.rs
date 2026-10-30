//! The MCP tools on the pull requests carrying out the org's issues (docs/pulls.md, §6.4): one tool
//! per `AppState` action (state/pulls.rs), as the window's commands are (commands/pulls.rs), so
//! Claude can link an issue to its PRs as the user does. A table of tools of its own,
//! `pulls_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::pulls::{Linked, Links, Pulls};

use super::{Removed, Server, message};
use crate::remote::pulls::{PullFilter, PullNamed};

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
    fn searches_every_pull_request_when_given_nothing() {
        let args = serde_json::from_value::<SearchArgs>(json!({})).unwrap();

        assert_eq!(args.filter, PullFilter::default());
        assert_eq!((args.cursor, args.limit), (None, None));
    }
}
