//! The org's GitHub repositories on the API (api/src/repositories.rs), which its agent reads as
//! the source of truth on its product, and the agent's questions of GitHub (api/src/github.rs),
//! which the API asks with the org's token: the token never reaches this desktop. Any member
//! reads the list and asks; only an admin changes the list (the API's 403 otherwise). The answers
//! are packages/core's (`github`).

use serde_json::{Map, Value, json};
use xsocial_core::github::{Repositories, Repository};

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
