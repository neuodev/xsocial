//! The actions on the org's GitHub repositories, which its agent reads as the source of truth on
//! its product (what shipped, what is planned), on each one's layers (the order its pull
//! requests' changed files are read: docs/pulls.md), and on the agent's questions of GitHub. Each
//! lives once, here, on `AppState`; the window's commands (commands/github.rs) and the MCP tools
//! (mcp/github.rs) are thin wrappers over them.
//!
//! A repository is named as GitHub names it, "acme/app", whatever its case, as Claude knows it.
//! A question is a GraphQL query, asked through the API with the org's token, which never reaches
//! this desktop (api/src/github.rs): only reading, never changing anything on GitHub.

use serde_json::{Map, Value};
use xsocial_core::edits::{Edit, Edited, edited};
use xsocial_core::github::{Name, Repository, check_github_token};
use xsocial_core::layers::{Layer, NewLayer};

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

    /// The org's repository `repository`'s ("acme/app") layers, in the order its pull requests'
    /// changed files are read (docs/pulls.md); none until an admin sets them.
    pub async fn repository_layers(&self, repository: &str) -> Result<Vec<Layer>, Error> {
        let remote = self.account.remote()?;
        let listed = listed(&remote, repository).await?;
        remote
            .repository_layers(&listed.id)
            .await?
            .ok_or_else(|| no_such_repository(repository))
    }

    /// Puts `layers` in place of the org's repository `repository`'s ("acme/app"), whole and in
    /// their order, a kept layer by its id, a new one without (an admin's action, Settings'
    /// list); the layers as kept, trimmed, with their ids. Refused, saying why, for a list core's
    /// `check_layers` refuses (more than 12, a name twice or "Other", …) or an unknown id.
    pub async fn set_repository_layers(
        &self,
        repository: &str,
        layers: &[NewLayer],
    ) -> Result<Vec<Layer>, Error> {
        let remote = self.account.remote()?;
        let listed = listed(&remote, repository).await?;
        let kept = remote
            .set_repository_layers(&listed.id, layers)
            .await?
            .ok_or_else(|| no_such_repository(repository))?;
        (self.notify)(&[Topic::Settings]);
        Ok(kept)
    }

    /// Adds the layer `name`, holding what `description` says, to the org's repository
    /// `repository`'s ("acme/app") at `place` (1 for first; last when none or past the end), the
    /// others kept by their ids (an admin's action); the layer, with its new id.
    pub async fn add_repository_layer(
        &self,
        repository: &str,
        layer: (&str, &str),
        place: Option<usize>,
    ) -> Result<Layer, Error> {
        let (name, description) = layer;
        let before = self.repository_layers(repository).await?;
        let new = NewLayer {
            id: None,
            name: name.to_string(),
            description: description.to_string(),
        };
        let kept = self
            .set_repository_layers(repository, &added(&before, new, place))
            .await?;

        // The one new id among those kept.
        kept.into_iter()
            .find(|layer| !before.iter().any(|old| old.id == layer.id))
            .ok_or_else(|| Error("the layer was saved without an id".to_string()))
    }

    /// Renames the org's repository `repository`'s ("acme/app") layer `id` and moves it to
    /// `place` (1 for first), each when given (an admin's action); the layer, its id kept.
    pub async fn update_repository_layer(
        &self,
        repository: &str,
        id: &str,
        change: &LayerChange,
    ) -> Result<Layer, Error> {
        let before = self.repository_layers(repository).await?;
        let after = changed(&before, id, change).ok_or_else(|| no_such_layer(id))?;
        let kept = self.set_repository_layers(repository, &after).await?;
        kept.into_iter()
            .find(|layer| layer.id == id)
            .ok_or_else(|| no_such_layer(id))
    }

    /// Makes `edits` to the org's repository `repository`'s ("acme/app") layer `id`'s
    /// description as it stands now, and saves it, the others as they are (an admin's action):
    /// what an agent changes of a description, the changes only (core's `edits`). The changes
    /// made, for the agent's panel; refused in words, nothing saved, when an edit names what
    /// isn't there once or the description would no longer do (blank, over 300 characters).
    pub async fn edit_repository_layer(
        &self,
        repository: &str,
        id: &str,
        edits: &[Edit],
    ) -> Result<Edited, Error> {
        let before = self.repository_layers(repository).await?;
        let layer = before
            .iter()
            .find(|layer| layer.id == id)
            .ok_or_else(|| no_such_layer(id))?;
        let (description, made) = edited(&layer.description, edits).map_err(Error)?;
        let change = LayerChange {
            description: Some(description),
            ..LayerChange::default()
        };
        let after = changed(&before, id, &change).ok_or_else(|| no_such_layer(id))?;
        self.set_repository_layers(repository, &after).await?;
        Ok(made)
    }

    /// Takes the org's repository `repository`'s ("acme/app") layer `id` away, the others kept
    /// in their order (an admin's action).
    pub async fn remove_repository_layer(&self, repository: &str, id: &str) -> Result<(), Error> {
        let before = self.repository_layers(repository).await?;
        if !before.iter().any(|layer| layer.id == id) {
            return Err(no_such_layer(id));
        }
        let after: Vec<NewLayer> = before
            .iter()
            .filter(|layer| layer.id != id)
            .map(NewLayer::from)
            .collect();
        self.set_repository_layers(repository, &after).await?;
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

/// What changes of a layer: each part given replaces what it had, each left out stays; `place`
/// moves it (1 for first; last when past the end).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerChange {
    pub name: Option<String>,
    pub description: Option<String>,
    pub place: Option<usize>,
}

/// `layers` as saved again, each by its id, with `new` put at `place` (1 for first; last when
/// none, or past the end).
///
///   [A, B], new C, place 1 → [C, A, B]; place none or 9 → [A, B, C]
fn added(layers: &[Layer], new: NewLayer, place: Option<usize>) -> Vec<NewLayer> {
    let mut after: Vec<NewLayer> = layers.iter().map(NewLayer::from).collect();
    after.insert(index_of(place, after.len()), new);
    after
}

/// `layers` as saved again, each by its id, with the layer `id` changed as `change` says;
/// `None` when there is no such layer.
///
///   [A, B, C], B renamed "Web", place 1 → [Web, A, C]
fn changed(layers: &[Layer], id: &str, change: &LayerChange) -> Option<Vec<NewLayer>> {
    let mut after: Vec<NewLayer> = layers.iter().map(NewLayer::from).collect();
    let at = after
        .iter()
        .position(|layer| layer.id.as_deref() == Some(id))?;
    let mut layer = after.remove(at);

    // Its words, each as given; then its place, its own when none is given.
    if let Some(name) = &change.name {
        layer.name.clone_from(name);
    }
    if let Some(description) = &change.description {
        layer.description.clone_from(description);
    }
    let to = change
        .place
        .map_or(at, |place| index_of(Some(place), after.len()));
    after.insert(to, layer);
    Some(after)
}

/// Where in a list of `count` a layer goes at `place`, counted from 1 as a person counts: 0 for
/// the first, the end when none, 0 or past it.
///
/// | place | count | index |
/// | ----- | ----- | ----- |
/// | 1     | 3     | 0     |
/// | 3     | 3     | 2     |
/// | 9     | 3     | 3     |
/// | none  | 3     | 3     |
fn index_of(place: Option<usize>, count: usize) -> usize {
    match place {
        Some(place) if (1..=count).contains(&place) => place - 1,
        _ => count,
    }
}

fn no_such_layer(id: &str) -> Error {
    Error(format!(
        "no layer {id} in this repository: its layers' ids are in list_repository_layers"
    ))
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
    // an admin lists a repository by its address, describes it anew, sets its layers, asks GitHub
    // with the org's token (which only shows as its hint), and takes it off; each change tells
    // the window.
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

        // Its layers: none at first, then set whole and in order (trimmed), each given an id,
        // read back by any casing of its name; a list the API refuses changes nothing.
        let layer = |name: &str, description: &str| NewLayer {
            id: None,
            name: name.to_string(),
            description: description.to_string(),
        };
        let names = |layers: &[Layer]| -> Vec<String> {
            layers.iter().map(|layer| layer.name.clone()).collect()
        };
        assert!(app.repository_layers("acme/app").await.unwrap().is_empty());
        let layers = [layer(" Schema ", "SQL migrations"), layer("UI", "React")];
        let kept = app
            .set_repository_layers("Acme/App", &layers)
            .await
            .unwrap();
        assert_eq!(names(&kept), ["Schema", "UI"]);
        assert_ne!(kept[0].id, kept[1].id);
        assert_eq!(app.repository_layers("acme/app").await.unwrap(), kept);
        let twice = [layer("UI", "x"), layer("ui", "y")];
        assert!(app.set_repository_layers("acme/app", &twice).await.is_err());
        assert!(app.repository_layers("acme/www").await.is_err());
        assert_eq!(app.repository_layers("acme/app").await.unwrap(), kept);
        let (schema, ui) = (kept[0].id.clone(), kept[1].id.clone());

        // One at a time by its id, as the agent does: added at a place, renamed and moved, its
        // description edited by pieces (the changes coming back as hunks), and removed; each
        // other layer keeping its id.
        let models = app
            .add_repository_layer(
                "acme/app",
                ("Models", "Queries under api/src/models"),
                Some(2),
            )
            .await
            .unwrap();
        let now = app.repository_layers("acme/app").await.unwrap();
        assert_eq!(names(&now), ["Schema", "Models", "UI"]);
        let rename = LayerChange {
            name: Some("Web".to_string()),
            place: Some(1),
            ..LayerChange::default()
        };
        let web = app
            .update_repository_layer("acme/app", &ui, &rename)
            .await
            .unwrap();
        assert_eq!((web.id.as_str(), web.name.as_str()), (ui.as_str(), "Web"));
        let edit = |old: &str, new: &str| Edit {
            old: old.to_string(),
            new: new.to_string(),
            all: false,
        };
        let longer = [edit(
            "SQL migrations",
            "SQL migrations under `api/migrations`",
        )];
        let made = app
            .edit_repository_layer("acme/app", &schema, &longer)
            .await
            .unwrap();
        assert!(!made.hunks.is_empty());
        app.remove_repository_layer("acme/app", &models.id)
            .await
            .unwrap();
        let now = app.repository_layers("acme/app").await.unwrap();
        assert_eq!(names(&now), ["Web", "Schema"]);
        assert_eq!(now[1].id, schema, "its id kept");
        assert_eq!(now[1].description, "SQL migrations under `api/migrations`");

        // A piece not there, a description edited blank, or a layer of no such id: refused,
        // nothing saved.
        let missing = [edit("Nothing like it", "x")];
        assert!(
            app.edit_repository_layer("acme/app", &schema, &missing)
                .await
                .is_err()
        );
        let blank = [edit("SQL migrations under `api/migrations`", "")];
        assert!(
            app.edit_repository_layer("acme/app", &schema, &blank)
                .await
                .is_err()
        );
        assert!(
            app.remove_repository_layer("acme/app", "nothing")
                .await
                .is_err()
        );
        assert_eq!(app.repository_layers("acme/app").await.unwrap(), now);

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
            9,
            "added, updated; layers set, one added, renamed, edited, removed; token; removed"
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

    /// Kept layers named `names`, each its own id: "A" is `a`.
    fn kept(names: &[&str]) -> Vec<Layer> {
        names
            .iter()
            .map(|name| Layer {
                id: name.to_lowercase(),
                name: name.to_string(),
                description: "x".to_string(),
            })
            .collect()
    }

    /// The names of a list to save, and its ids (none for a new layer): "A a", "C -".
    fn saved(layers: &[NewLayer]) -> Vec<String> {
        layers
            .iter()
            .map(|layer| format!("{} {}", layer.name, layer.id.as_deref().unwrap_or("-")))
            .collect()
    }

    #[test]
    fn adds_a_layer_at_its_place_keeping_the_others_ids() {
        let new = || NewLayer {
            id: None,
            name: "C".to_string(),
            description: "x".to_string(),
        };

        assert_eq!(
            saved(&added(&kept(&["A", "B"]), new(), Some(1))),
            ["C -", "A a", "B b"]
        );
        assert_eq!(
            saved(&added(&kept(&["A", "B"]), new(), None)),
            ["A a", "B b", "C -"]
        );
        assert_eq!(
            saved(&added(&kept(&["A", "B"]), new(), Some(9))),
            ["A a", "B b", "C -"]
        );
    }

    #[test]
    fn renames_moves_and_describes_a_layer_by_its_id() {
        let layers = kept(&["A", "B", "C"]);
        let change = LayerChange {
            name: Some("Web".to_string()),
            place: Some(1),
            ..LayerChange::default()
        };

        assert_eq!(
            saved(&changed(&layers, "b", &change).unwrap()),
            ["Web b", "A a", "C c"]
        );
        let described = LayerChange {
            description: Some("React".to_string()),
            ..LayerChange::default()
        };
        let after = changed(&layers, "c", &described).unwrap();
        assert_eq!(saved(&after), ["A a", "B b", "C c"], "in its place");
        assert_eq!(after[2].description, "React");
        assert_eq!(changed(&layers, "z", &change), None, "no such layer");
    }

    #[test]
    fn counts_a_place_from_one() {
        assert_eq!(index_of(Some(1), 3), 0);
        assert_eq!(index_of(Some(3), 3), 2);
        assert_eq!(index_of(Some(0), 3), 3, "none before the first: the end");
        assert_eq!(index_of(Some(9), 3), 3);
        assert_eq!(index_of(None, 3), 3);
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
