//! The MCP tools on the org's GitHub repositories: one tool per `AppState` action
//! (state/github.rs), as the window's commands are (commands/github.rs), so Claude reads the
//! org's product where it is made (what shipped last week, what a feature does), lists or
//! describes a repository when the user asks, and reads or sets its layers (the order its pull
//! requests' changed files are read: docs/pulls.md). A table of tools of its own,
//! `github_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use xsocial_core::edits::{Edit, Edited};
use xsocial_core::github::Repository;
use xsocial_core::layers::{Layer, Layers};

use super::{Done, Removed, Server, done, message};
use crate::state::github::{Describing, LayerChange};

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
pub struct AddLayerArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
    /// One line, 1 to 40 characters, unique in the repository whatever its case, never "Other".
    pub name: String,
    /// Which files it holds, in markdown, 1 to 300 characters: name folders and kinds of files
    /// ("SQL migrations under `api/migrations`"), which is how a changed file is placed in it.
    pub description: String,
    /// Where it goes in the order, 1 for first; last when left out.
    #[serde(default)]
    pub place: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateLayerArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
    /// The layer's id, from list_repository_layers.
    pub layer: String,
    /// Its new name; left out, it keeps its own.
    #[serde(default)]
    pub name: Option<String>,
    /// Where it moves in the order, 1 for first; left out, it stays.
    #[serde(default)]
    pub place: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditLayerArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
    /// The layer's id, from list_repository_layers.
    pub layer: String,
    /// The changes to its description, made in turn.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayerArgs {
    /// The repository's name, from list_repositories: "acme/app".
    pub repository: String,
    /// The layer's id, from list_repository_layers.
    pub layer: String,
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
        description = "A repository's layers (by its name from list_repositories: \"acme/app\"), in the order its pull requests' changed files are read, the base first: each with its `id` (what the other layer tools take), its `name` (\"Schema\") and its `description` in markdown, of the files it holds (\"SQL migrations under `api/migrations`\"). A changed file is placed in one of them, in that order; one fitting none goes to \"Other\", last. None until an admin sets them."
    )]
    async fn list_repository_layers(
        &self,
        Parameters(args): Parameters<RepositoryArgs>,
    ) -> Result<Json<Layers>, String> {
        let layers = self
            .state
            .repository_layers(&args.repository)
            .await
            .map_err(message)?;
        Ok(Json(Layers { layers }))
    }

    #[tool(
        description = "Adds a layer to a repository (by its name: \"acme/app\"), when the user asks: its one-line `name` (unique whatever its case, never \"Other\", kept for what fits no layer), its `description` in markdown of the files it holds (name folders and kinds of files: that is how a changed file is placed in it), and its `place` in the order, 1 for first (the base: schema, models, … the UI last), last when left out. At most 12 layers. Only an admin can. Returns the layer, with its new id."
    )]
    async fn add_repository_layer(
        &self,
        Parameters(args): Parameters<AddLayerArgs>,
    ) -> Result<Json<Layer>, String> {
        let added = self
            .state
            .add_repository_layer(
                &args.repository,
                (&args.name, &args.description),
                args.place,
            )
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Renames one of a repository's layers (by its `layer` id from list_repository_layers) and moves it to a `place` in the order (1 for first), each when given, when the user asks; the others keep their places. Its description is changed with edit_repository_layer, never here. Only an admin can. Returns the layer, its id kept."
    )]
    async fn update_repository_layer(
        &self,
        Parameters(args): Parameters<UpdateLayerArgs>,
    ) -> Result<Json<Layer>, String> {
        let change = LayerChange {
            name: args.name,
            place: args.place,
            ..LayerChange::default()
        };
        let updated = self
            .state
            .update_repository_layer(&args.repository, &args.layer, &change)
            .await
            .map_err(message)?;
        Ok(Json(updated))
    }

    #[tool(
        description = "Edits one of a repository's layers' description (by its `layer` id from list_repository_layers), when the user asks, as a file is edited: each of `edits` names a piece of the description exactly as it stands now (`old`, read with list_repository_layers; with enough around it to stand only once, or `all` for every place) and what goes in its place (`new`; empty to take it out), made in turn. Give only what changes, never the description again. The description stays 1 to 300 characters of markdown saying which files the layer holds. Only an admin can. A piece not there, or there more than once, is refused and nothing changes. Returns the changes made."
    )]
    async fn edit_repository_layer(
        &self,
        Parameters(args): Parameters<EditLayerArgs>,
    ) -> Result<Json<Edited>, String> {
        let made = self
            .state
            .edit_repository_layer(&args.repository, &args.layer, &args.edits)
            .await
            .map_err(message)?;
        Ok(Json(made))
    }

    #[tool(
        description = "Removes one of a repository's layers (by its `layer` id from list_repository_layers); the others keep their order, and the files it held go to the layers left, or to \"Other\". Only an admin can, and only when the user asks."
    )]
    async fn remove_repository_layer(
        &self,
        Parameters(args): Parameters<LayerArgs>,
    ) -> Result<Json<Removed>, String> {
        self.state
            .remove_repository_layer(&args.repository, &args.layer)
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn edits_one_layers_description_by_its_id_never_the_whole_list() {
        let read = |args| serde_json::from_value::<EditLayerArgs>(args);

        let args = read(json!({
            "repository": "acme/app",
            "layer": "l1",
            "edits": [{ "old": "SQL migrations", "new": "SQL migrations under api/migrations" }],
        }))
        .unwrap();

        assert_eq!(args.layer, "l1");
        assert!(!args.edits[0].all, "one place unless said");
        let whole = json!({ "repository": "acme/app", "layers": [{ "name": "UI" }] });
        assert!(read(whole).is_err(), "a layer's edits, not the list again");
    }

    #[test]
    fn renames_or_moves_a_layer_by_its_id_but_never_writes_its_description() {
        let read = |args| serde_json::from_value::<UpdateLayerArgs>(args);

        let moved = read(json!({ "repository": "acme/app", "layer": "l1", "place": 1 })).unwrap();
        assert_eq!((moved.name, moved.place), (None, Some(1)));
        let described = json!({ "repository": "acme/app", "layer": "l1", "description": "x" });
        assert!(read(described).is_err(), "edit_repository_layer changes it");
    }
}
