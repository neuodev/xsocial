//! The org's GitHub repositories on the API (api/src/repositories.rs), which its agent reads as
//! the source of truth on its product, with each one's layers, which order its pull requests'
//! changed files (docs/pulls.md), and the agent's questions of GitHub (api/src/github.rs), which
//! the API asks with the org's token: the token never reaches this desktop. Any member reads the
//! list, the layers, and asks; only an admin changes the list or the layers (the API's 403
//! otherwise). The answers are packages/core's (`github`, `layers`).

use serde_json::{Map, Value, json};
use xsocial_core::github::{Repositories, Repository};
use xsocial_core::layers::{Layer, Layers, NewLayer};

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

/// What is said of a repository: what it is, and what to know when reading it (`None` for
/// nothing).
pub struct Said<'a> {
    pub description: &'a str,
    pub context: Option<&'a str>,
}

impl Remote {
    /// The org's repositories, by owner and name.
    pub async fn repositories(&self) -> Result<Vec<Repository>, Error> {
        let listed: Repositories = self.get("/repositories").await?;
        Ok(listed.repositories)
    }

    /// Lists the repository `repository` names ("acme/app", or its address on github.com), as
    /// `said` describes it; the repository. Refused for one listed already, or a list of 20.
    pub async fn add_repository(
        &self,
        repository: &str,
        said: Said<'_>,
    ) -> Result<Repository, Error> {
        let body = json!({
            "repository": repository,
            "description": said.description,
            "context": said.context,
        });
        self.post("/repositories", body).await
    }

    /// Says anew what the org's repository `id` is; `None` when it has none.
    pub async fn update_repository(
        &self,
        id: &str,
        said: Said<'_>,
    ) -> Result<Option<Repository>, Error> {
        let body = json!({ "description": said.description, "context": said.context });
        self.put_or_missing(&format!("/repositories/{}", segment(id)), body)
            .await
    }

    /// Takes the org's repository `id` off the list; false when there was none.
    pub async fn remove_repository(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/repositories/{}", segment(id)))
            .await
    }

    /// The org's repository `id`'s layers, in their order; `None` when it has no such repository.
    pub async fn repository_layers(&self, id: &str) -> Result<Option<Vec<Layer>>, Error> {
        let path = format!("/repositories/{}/layers", segment(id));
        let read: Option<Layers> = self.maybe(&path).await?;
        Ok(read.map(|read| read.layers))
    }

    /// Puts `layers` in place of the org's repository `id`'s, whole and in their order, a kept
    /// layer by its id, a new one without; the layers as kept, trimmed, with their ids, or `None`
    /// when it has no such repository. Refused for a list core's `check_layers` refuses, saying
    /// why, or an id the repository has no layer of.
    pub async fn set_repository_layers(
        &self,
        id: &str,
        layers: &[NewLayer],
    ) -> Result<Option<Vec<Layer>>, Error> {
        let path = format!("/repositories/{}/layers", segment(id));
        let kept: Option<Layers> = self
            .put_or_missing(&path, json!({ "layers": layers }))
            .await?;
        Ok(kept.map(|kept| kept.layers))
    }

    /// Asks GitHub the GraphQL `query`, with its `variables`, through the API; GitHub's answer as
    /// it came, `{ "data": { … }, "errors": [ … ] }`. Refused for a document that doesn't only
    /// read, while the org has no token, or when GitHub refused.
    pub async fn query_github(
        &self,
        query: &str,
        variables: Option<&Map<String, Value>>,
    ) -> Result<Value, Error> {
        let body = json!({ "query": query, "variables": variables });
        self.post("/github/graphql", body).await
    }
}
