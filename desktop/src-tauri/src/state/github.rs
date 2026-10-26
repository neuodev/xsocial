//! The actions on the org's GitHub repositories, which its agent reads as the source of truth on
//! its product (what shipped, what is planned), and on the agent's questions of GitHub. Each
//! lives once, here, on `AppState`; the window's commands (commands/github.rs) and the MCP tools
//! (mcp/github.rs) are thin wrappers over them.
//!
//! A repository is named as GitHub names it, "acme/app", whatever its case, as Claude knows it.
//! A question is a GraphQL query, asked through the API with the org's token, which never reaches
//! this desktop (api/src/github.rs): only reading, never changing anything on GitHub.

use serde_json::{Map, Value};
use xsocial_core::github::{Name, Repository, check_github_token};

use super::{AppState, Error, Topic};
use crate::remote::Remote;
use crate::remote::github::Said;

/// The longest answer from GitHub handed on, in characters of its JSON: about 25,000 tokens,
/// what Claude Code takes from one tool call before it cuts the rest.
const MAX_ANSWER_CHARS: usize = 100_000;

/// What is said of a repository, as the user or the agent wrote it: trimmed by the API, a blank
/// or missing context for none.
pub struct Describing<'a> {
    pub description: &'a str,
    pub context: Option<&'a str>,
}

impl AppState {
    /// The org's repositories, by owner and name.
    pub async fn repositories(&self) -> Result<Vec<Repository>, Error> {
        self.account.remote()?.repositories().await
    }

    /// Lists the repository `repository` names, "acme/app" or its address on github.com (an
    /// admin's action); the repository. Refused for one listed already, or a list of 20.
    pub async fn add_repository(
        &self,
        repository: &str,
        describing: Describing<'_>,
    ) -> Result<Repository, Error> {
        let added = self
            .account
            .remote()?
            .add_repository(repository, said(&describing))
            .await?;
        (self.notify)(&[Topic::Settings]);
        Ok(added)
    }

    /// Says anew what the org's repository `repository` ("acme/app") is (an admin's action); its
    /// owner and name stay.
    pub async fn update_repository(
        &self,
        repository: &str,
        describing: Describing<'_>,
    ) -> Result<Repository, Error> {
        let remote = self.account.remote()?;
        let listed = listed(&remote, repository).await?;
        let updated = remote
            .update_repository(&listed.id, said(&describing))
            .await?
            .ok_or_else(|| no_such_repository(repository))?;
        (self.notify)(&[Topic::Settings]);
        Ok(updated)
    }

    /// Takes the org's repository `repository` ("acme/app") off the list (an admin's action).
    pub async fn remove_repository(&self, repository: &str) -> Result<(), Error> {
        let remote = self.account.remote()?;
        let listed = listed(&remote, repository).await?;
        if !remote.remove_repository(&listed.id).await? {
            return Err(no_such_repository(repository));
        }
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// Saves the org's GitHub token, which the API reads the repositories with (an admin's
    /// action); an empty one clears it. Refused for what is plainly no token (a link).
    pub async fn set_github_token(&self, token: &str) -> Result<(), Error> {
        if let Some(problem) = check_github_token(token) {
            return Err(Error(problem.to_string()));
        }
        self.set_secret("github-token", token.trim()).await
    }

    /// Asks GitHub the GraphQL `query`, with its `variables`; GitHub's answer as it came,
    /// `{ "data": { … }, "errors": [ … ] }`. Refused for a document that doesn't only read, while
    /// the org has no token, when GitHub refused, or for an answer too long to hand on.
    pub async fn query_github(
        &self,
        query: &str,
        variables: Option<&Map<String, Value>>,
    ) -> Result<Value, Error> {
        let answer = self
            .account
            .remote()?
            .query_github(query, variables)
            .await?;
        if let Some(problem) = length_problem(&answer) {
            return Err(Error(problem));
        }
        Ok(answer)
    }
}

/// What is said, as the API takes it.
fn said<'a>(describing: &Describing<'a>) -> Said<'a> {
    Said {
        description: describing.description,
        context: describing.context,
    }
}

/// The org's repository `repository` names ("acme/app", or its address), whatever its case;
/// refused, naming those there are, when it lists none of that name.
async fn listed(remote: &Remote, repository: &str) -> Result<Repository, Error> {
    let wanted = Name::parse(repository).map_err(Error)?;
    let repositories = remote.repositories().await?;
    find(&repositories, &wanted)
        .cloned()
        .ok_or_else(|| no_such_repository(repository))
}

/// The repository of `repositories` named `wanted`, whatever its case: GitHub's names are.
///
/// | listed            | wanted      | found         |
/// | ----------------- | ----------- | ------------- |
/// | acme/app, acme/api| `ACME/App`  | acme/app      |
/// | acme/app          | `acme/www`  | none          |
fn find<'a>(repositories: &'a [Repository], wanted: &Name) -> Option<&'a Repository> {
    repositories.iter().find(|repository| {
        repository.owner.eq_ignore_ascii_case(&wanted.owner)
            && repository.name.eq_ignore_ascii_case(&wanted.name)
    })
}

fn no_such_repository(repository: &str) -> Error {
    Error(format!(
        "the org lists no repository {}: list_repositories gives those it does",
        repository.trim()
    ))
}

/// Why an answer of GitHub's is too long to hand on, or `None`: over [`MAX_ANSWER_CHARS`] of
/// JSON, it would be cut, so the question is asked again for less.
///
/// | answer's JSON        | result                                      |
/// | -------------------- | ------------------------------------------- |
/// | 2,000 characters     | `None`                                      |
/// | 150,000 characters   | "GitHub answered 150000 characters, …"      |
fn length_problem(answer: &Value) -> Option<String> {
    let length = answer.to_string().chars().count();
    (length > MAX_ANSWER_CHARS).then(|| {
        format!(
            "GitHub answered {length} characters, more than the {MAX_ANSWER_CHARS} that can be \
             read at once: ask again for fewer items (`first`), fewer fields, or a file's part \
             rather than all of it"
        )
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::tests::cloud_app;

    // On the API the tests share, asking a stand-in of GitHub (packages/testing/src/github.rs):
    // an admin lists a repository by its address, describes it anew, asks GitHub with the org's
    // token (which only shows as its hint), and takes it off; each change tells the window.
    #[tokio::test]
    async fn lists_describes_and_reads_the_orgs_repositories() {
        let (app, refreshes) = cloud_app().await;
        let describing = |description| Describing {
            description,
            context: Some("  Features ship as PRs merged into main.  "),
        };

        let added = app
            .add_repository("https://github.com/acme/app/pull/12", describing("The app"))
            .await
            .unwrap();
        assert_eq!((added.owner.as_str(), added.name.as_str()), ("acme", "app"));
        assert_eq!(
            added.context.as_deref(),
            Some("Features ship as PRs merged into main.")
        );
        let updated = app
            .update_repository("ACME/App", describing("The desktop app and API"))
            .await
            .unwrap();
        assert_eq!(updated.description, "The desktop app and API");
        assert!(
            app.update_repository("acme/www", describing("x"))
                .await
                .is_err()
        );
        assert_eq!(app.repositories().await.unwrap(), [updated]);

        // No token yet: GitHub isn't asked. With one, it is, and answers what was asked.
        let query = "{ viewer { login } }";
        let none = app.query_github(query, None).await.unwrap_err();
        assert!(none.0.contains("no GitHub token yet"), "{none}");
        app.set_github_token(" github_pat_desktop_tests_1234 ")
            .await
            .unwrap();
        let answer = app.query_github(query, None).await.unwrap();
        assert_eq!(answer["data"]["asked"]["query"], query);
        assert!(app.query_github("mutation { a }", None).await.is_err());
        assert!(
            app.set_github_token("https://github.com/settings")
                .await
                .is_err()
        );

        app.remove_repository("acme/app").await.unwrap();
        assert!(app.repositories().await.unwrap().is_empty());
        assert!(app.remove_repository("acme/app").await.is_err());
        assert_eq!(
            *refreshes.lock().unwrap(),
            4,
            "added, updated, token, removed"
        );
    }

    fn repository(owner: &str, name: &str) -> Repository {
        Repository {
            id: format!("{owner}/{name}"),
            owner: owner.to_string(),
            name: name.to_string(),
            description: "x".to_string(),
            context: None,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn finds_a_listed_repository_whatever_its_case() {
        let listed = [repository("acme", "app"), repository("acme", "api")];
        let named = |text: &str| Name::parse(text).unwrap();

        let found = find(&listed, &named("ACME/App")).map(|found| found.id.as_str());
        assert_eq!(found, Some("acme/app"));
        assert!(find(&listed, &named("acme/www")).is_none());
    }

    #[test]
    fn hands_on_an_answer_only_short_enough_to_read_whole() {
        let short = json!({ "data": { "viewer": { "login": "jane" } } });
        assert_eq!(length_problem(&short), None);

        let long = json!({ "data": { "text": "x".repeat(MAX_ANSWER_CHARS) } });
        let problem = length_problem(&long).unwrap();
        assert!(problem.contains("fewer items"), "{problem}");
    }
}
