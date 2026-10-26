//! The MCP tools on the org's GitHub repositories: one tool per `AppState` action
//! (state/github.rs), as the window's commands are (commands/github.rs), so Claude reads the
//! org's product where it is made (what shipped last week, what a feature does), and lists or
//! describes a repository when the user asks. A table of tools of its own, `github_router()`,
//! which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use xsocial_core::github::Repository;

use super::{Done, Removed, Server, done, message};
use crate::state::github::Describing;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueryGithubArgs {
    /// A GraphQL document of GitHub's API v4: one or more queries and their fragments, never a
    /// mutation or a subscription. Pass values as `$variables` rather than writing them in.
    pub query: String,
    /// The query's variables by name: `{ "q": "repo:acme/app is:pr is:merged merged:>=2026-10-19" }`.
    #[serde(default)]
    pub variables: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddRepositoryArgs {
    /// Its name on GitHub, "acme/app", or its address, "https://github.com/acme/app".
    pub repository: String,
    /// What it is, at most 300 characters: "The desktop app and its API".
    pub description: String,
    /// What to know when reading it, at most 4,000 characters: where features land, how
    /// releases are tagged, what to skip. Left out for nothing.
    #[serde(default)]
    pub context: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRepositoryArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
    /// What it is, replacing what it said.
    pub description: String,
    /// What to know when reading it, replacing what it said; left out or blank for nothing.
    #[serde(default)]
    pub context: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepositoryArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GithubTokenArgs {
    /// The GitHub token: a fine-grained personal access token, read-only, on the org's
    /// repositories ("github_pat_…"); empty to remove it.
    pub token: String,
}

/// GitHub's answer to a query, as it came: `{ "data": { "repository": { … } }, "errors": [ {
/// "type": "NOT_FOUND", "path": ["other"], "message": "…" } ] }`.
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct GithubAnswer {
    /// What it read, in the query's shape; null when it read nothing.
    #[serde(default)]
    pub data: Value,
    /// What it couldn't read, each with its `message` and `path`; none when it read it all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Value>,
}

/// The org's repositories: `{ "repositories": [ { "owner": "acme", "name": "app", … } ] }`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RepositoryList {
    pub repositories: Vec<Repository>,
}

#[tool_router(router = github_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The org's GitHub repositories, the source of truth on its product: each by `owner` and `name` (\"acme/app\"), with its `description` (what it is) and `context` (what to know when reading it: where features land, how releases are tagged, what to skip). Read them before query_github, to pick the right one and read it as the org means."
    )]
    async fn list_repositories(&self) -> Result<Json<RepositoryList>, String> {
        let repositories = self.state.repositories().await.map_err(message)?;
        Ok(Json(RepositoryList { repositories }))
    }

    #[tool(
        description = "Asks GitHub's GraphQL API (v4) a query about the org's repositories (list_repositories), with the org's token, which you never see, and returns GitHub's answer as it came: `data`, and `errors` for what it couldn't read (a repository the token can't see, a field that doesn't exist). Only reads: a mutation or a subscription is refused. Use it for what the org shipped and is making: pull requests merged in a span (search with `repo:acme/app is:pr is:merged merged:>=2026-10-19`), releases and their notes, commits on the default branch, issues, a file's text (`object(expression: \"main:README.md\") { ... on Blob { text } }`). Ask for the fields you need and at most 50 items at a time, paging with `pageInfo { hasNextPage endCursor }` and `after:`; an answer over 100,000 characters is refused, to ask again for less. Follow the github skill's recipes when it is there."
    )]
    async fn query_github(
        &self,
        Parameters(args): Parameters<QueryGithubArgs>,
    ) -> Result<Json<GithubAnswer>, String> {
        let answer = self
            .state
            .query_github(&args.query, args.variables.as_ref())
            .await
            .map_err(message)?;
        // GitHub's two fields, read as they came; anything else it adds (`extensions`) is
        // nothing to the agent.
        let answer: GithubAnswer = serde_json::from_value(answer)
            .map_err(|error| format!("GitHub answered in a shape it never does: {error}"))?;
        Ok(Json(answer))
    }

    #[tool(
        description = "Lists one of the org's GitHub repositories for the agent to read, when the user asks: by its name or address, with what it is and what to know when reading it. Only an admin can; at most 20, each once. Returns the repository."
    )]
    async fn add_repository(
        &self,
        Parameters(args): Parameters<AddRepositoryArgs>,
    ) -> Result<Json<Repository>, String> {
        let describing = Describing {
            description: &args.description,
            context: args.context.as_deref(),
        };
        let added = self
            .state
            .add_repository(&args.repository, describing)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Says anew what one of the org's repositories is and what to know when reading it, when the user asks: both replace what they said. Only an admin can. Returns the repository."
    )]
    async fn update_repository(
        &self,
        Parameters(args): Parameters<UpdateRepositoryArgs>,
    ) -> Result<Json<Repository>, String> {
        let describing = Describing {
            description: &args.description,
            context: args.context.as_deref(),
        };
        let updated = self
            .state
            .update_repository(&args.repository, describing)
            .await
            .map_err(message)?;
        Ok(Json(updated))
    }

    #[tool(
        description = "Takes one of the org's repositories off the list the agent reads, when the user asks. Only an admin can."
    )]
    async fn remove_repository(
        &self,
        Parameters(args): Parameters<RepositoryArgs>,
    ) -> Result<Json<Removed>, String> {
        self.state
            .remove_repository(&args.repository)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed: true }))
    }

    #[tool(
        description = "Saves the org's GitHub token, which query_github reads the repositories with, replacing any saved one; an empty token removes it. Only an admin can. The token can be set but never read back: it stays on Xsocial's server."
    )]
    async fn set_github_token(
        &self,
        Parameters(args): Parameters<GithubTokenArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_github_token(&args.token)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }
}
