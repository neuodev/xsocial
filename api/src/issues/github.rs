//! What the pull requests' routes (pulls.rs) ask GitHub, and how they read its answers: the
//! picker's search, and the PRs linked to an issue, each one GraphQL query asked with the org's
//! token (crate::github, `ask`), built with core's declarative builder (xsocial_core::graphql).
//! Pure: the queries, their variables and the reading are tested natively, without GitHub.
//!
//! GitHub answers a PR as [`pull`] selects it and [`Node`] reads it, the two naming the same
//! fields; each is kept only when it is on one of the org's listed repositories, so a search
//! naming another repository (`repo:other/x` typed in the picker) finds nothing outside the list.

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Value, json};
use xsocial_core::github::Repository;
use xsocial_core::graphql::{Fragment, Query, Selects, enumeration, variable};
use xsocial_core::pulls::{Author, Pull, Pulls, State};

/// What is read of every PR, as [`Node`] reads it: its number, title and state, who opened it,
/// its branches and head commit, its size, and the repository it is on.
fn pull() -> Fragment {
    Fragment::on("PullRequest")
        .select([
            "number",
            "title",
            "state",
            "isDraft",
            "url",
            "createdAt",
            "updatedAt",
            "headRefName",
            "baseRefName",
            "headRefOid",
            "additions",
            "deletions",
            "changedFiles",
        ])
        .field("author", |author| author.select(["login", "avatarUrl"]))
        .field("repository", |repository| {
            repository
                .field("owner", |owner| owner.select(["login"]))
                .select(["name"])
        })
}

/// The picker's search: a page of `$first` PRs matching `$q` from GitHub's cursor `$after` (null
/// for the first page), and whether another page follows. A search result that isn't a PR (an
/// issue) selects nothing, and is left out as it is read.
fn search() -> Query {
    Query::named("Search")
        .variable("q", "String!")
        .variable("first", "Int!")
        .variable("after", "String")
        .field("search", |search| {
            search
                .args([
                    ("type", enumeration("ISSUE")),
                    ("query", variable("q")),
                    ("first", variable("first")),
                    ("after", variable("after")),
                ])
                .field("pageInfo", |info| info.select(["hasNextPage", "endCursor"]))
                .field("nodes", |nodes| {
                    nodes.on("PullRequest", |found| found.include(&pull()))
                })
        })
}

/// The PRs `pulls` names (each its repository's owner and name, and its number), in one query,
/// one alias each, `p0`, `p1`, …: their names and numbers are printed as GraphQL literals, which
/// the builder escapes, so no text of theirs can change the query.
///
/// ```graphql
/// query Pulls {
///   p0: repository(owner: "acme", name: "app") { pullRequest(number: 118) { … } }
/// }
/// ```
fn details(pulls: &[(&str, &str, u32)]) -> Query {
    let aliased = pulls
        .iter()
        .enumerate()
        .map(|(index, pull)| (format!("p{index}"), *pull));
    Query::named("Pulls").fields(
        "repository",
        aliased,
        |repository, (owner, name, number)| {
            repository
                .args([("owner", owner.into()), ("name", name.into())])
                .field("pullRequest", |found| {
                    found.args([("number", number.into())]).include(&pull())
                })
        },
    )
}

/// The picker's search as GitHub's GraphQL endpoint takes it, a page of `first` from the cursor
/// `after` (none for the first page); why it couldn't be built otherwise.
///
/// `q` is [`search_text`]'s: `is:pr repo:acme/app repo:acme/www hiring sort:updated-desc`.
pub fn search_body(
    repositories: &[Repository],
    search_for: &str,
    (first, after): (usize, Option<&str>),
) -> Result<Value, String> {
    let query = search().print()?;
    Ok(json!({
        "query": query,
        "variables": { "q": search_text(repositories, search_for), "first": first, "after": after },
    }))
}

/// GitHub's search for the PRs of `repositories` matching `search`, latest updated first.
///
/// | repositories       | search      | text                                                       |
/// | ------------------ | ----------- | ---------------------------------------------------------- |
/// | acme/app           | `""`        | `is:pr repo:acme/app sort:updated-desc`                    |
/// | acme/app, acme/www | `" hiring"` | `is:pr repo:acme/app repo:acme/www hiring sort:updated-desc` |
pub fn search_text(repositories: &[Repository], search: &str) -> String {
    let repos = repositories
        .iter()
        .map(|repository| format!("repo:{}/{}", repository.owner, repository.name));
    let search = Some(search.trim()).filter(|search| !search.is_empty());
    ["is:pr".to_string()]
        .into_iter()
        .chain(repos)
        .chain(search.map(str::to_string))
        .chain(["sort:updated-desc".to_string()])
        .collect::<Vec<_>>()
        .join(" ")
}

/// The PRs `pulls` names, as GitHub's GraphQL endpoint takes them ([`details`]); why they
/// couldn't be asked otherwise (none named: "the query Pulls selects nothing").
pub fn details_body(pulls: &[(&str, &str, u32)]) -> Result<Value, String> {
    let query = details(pulls).print()?;
    Ok(json!({ "query": query }))
}

/// A page of the picker's PRs from GitHub's `answer` to [`search_body`]: each PR on one of
/// `repositories`, and the next page's cursor while GitHub has one. A search result that isn't a
/// PR, or is on another repository, is left out. Why it can't be read otherwise: GitHub's first
/// error ("Something went wrong").
pub fn read_search(answer: &Value, repositories: &[Repository]) -> Result<Pulls, String> {
    let search = answer
        .pointer("/data/search")
        .filter(|search| search.is_object())
        .ok_or_else(|| first_error(answer))?;

    // The PRs it found, each read only when it is one of the org's repositories'.
    let pulls = search["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| read_pull(node, repositories))
        .collect();

    // The next page, from GitHub's own cursor, while it has one more.
    let next = search
        .pointer("/pageInfo/hasNextPage")
        .and_then(Value::as_bool)
        .filter(|more| *more)
        .and_then(|_| search.pointer("/pageInfo/endCursor"))
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(Pulls { pulls, next })
}

/// The PRs GitHub's `answer` to [`details_body`] holds, on `repositories`, whatever their
/// aliases: a PR GitHub can't see answers `null`, with an error beside it, and is simply not
/// there. An error saying why when the answer holds no data at all.
pub fn read_details(answer: &Value, repositories: &[Repository]) -> Result<Vec<Pull>, String> {
    let data = answer
        .get("data")
        .and_then(Value::as_object)
        .ok_or_else(|| first_error(answer))?;

    // `{ "p0": { "pullRequest": { … } }, "p1": null }` → the one PR.
    let pulls = data
        .values()
        .filter_map(|repository| repository.get("pullRequest"))
        .filter_map(|node| read_pull(node, repositories))
        .collect();
    Ok(pulls)
}

/// A PR as GitHub answers it ([`PULL`]).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    number: u32,
    title: String,
    /// `OPEN`, `CLOSED` or `MERGED`.
    state: String,
    is_draft: bool,
    url: String,
    /// "2026-10-30T12:00:00Z".
    created_at: String,
    updated_at: String,
    author: Option<NodeAuthor>,
    head_ref_name: String,
    base_ref_name: String,
    head_ref_oid: String,
    additions: u32,
    deletions: u32,
    changed_files: u32,
    repository: NodeRepository,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodeAuthor {
    login: String,
    avatar_url: String,
}

#[derive(Deserialize)]
struct NodeRepository {
    owner: NodeOwner,
    name: String,
}

#[derive(Deserialize)]
struct NodeOwner {
    login: String,
}

/// The PR GitHub answered as `node`, when it is one, on one of `repositories` (whatever its
/// case: GitHub writes "Acme/App" as the owner named it); `None` for anything else, an issue
/// among search results (`{}`) or `null` included.
fn read_pull(node: &Value, repositories: &[Repository]) -> Option<Pull> {
    let node = Node::deserialize(node).ok()?;

    // The org's repository it is on, by its names.
    let repository = repositories.iter().find(|repository| {
        repository
            .owner
            .eq_ignore_ascii_case(&node.repository.owner.login)
            && repository.name.eq_ignore_ascii_case(&node.repository.name)
    })?;

    // GitHub's state, a draft told apart from an open PR: OPEN + isDraft → draft.
    let state = match (node.state.as_str(), node.is_draft) {
        ("MERGED", _) => State::Merged,
        ("CLOSED", _) => State::Closed,
        (_, true) => State::Draft,
        _ => State::Open,
    };

    Some(Pull {
        repository_id: repository.id.clone(),
        owner: repository.owner.clone(),
        name: repository.name.clone(),
        number: node.number,
        title: node.title,
        state,
        url: node.url,
        author: node.author.map(|author| Author {
            login: author.login,
            avatar_url: author.avatar_url,
        }),
        head_ref: node.head_ref_name,
        base_ref: node.base_ref_name,
        head_sha: node.head_ref_oid,
        additions: node.additions,
        deletions: node.deletions,
        changed_files: node.changed_files,
        created_at: ms(&node.created_at)?,
        updated_at: ms(&node.updated_at)?,
    })
}

/// A time GitHub writes, in milliseconds: "2026-10-30T12:00:00Z" → 1793361600000.
fn ms(time: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(time)
        .ok()
        .map(|time| time.timestamp_millis())
}

/// GitHub's first error in `answer` (`{ "errors": [ { "message": "…" } ] }`), for an answer
/// without the data asked; a sentence of our own when it gave none.
fn first_error(answer: &Value) -> String {
    answer
        .pointer("/errors/0/message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| "GitHub answered without the pull requests asked.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(owner: &str, name: &str) -> Repository {
        Repository {
            id: format!("{owner}-{name}"),
            owner: owner.to_string(),
            name: name.to_string(),
            description: "x".to_string(),
            context: None,
            created_at: 1,
            updated_at: 1,
        }
    }

    /// A PR as GitHub answers it: `owner/name#number`, its state and whether a draft.
    fn node(owner: &str, name: &str, number: u32, (state, draft): (&str, bool)) -> Value {
        json!({
            "number": number, "title": format!("PR {number}"), "state": state, "isDraft": draft,
            "url": format!("https://github.com/{owner}/{name}/pull/{number}"),
            "createdAt": "2026-10-30T12:00:00Z", "updatedAt": "2026-10-30T13:00:00Z",
            "author": { "login": "jane", "avatarUrl": "https://avatars.githubusercontent.com/u/1" },
            "headRefName": "feat/pulls", "baseRefName": "main", "headRefOid": "9f3c",
            "additions": 412, "deletions": 37, "changedFiles": 14,
            "repository": { "owner": { "login": owner }, "name": name },
        })
    }

    #[test]
    fn searches_the_listed_repositories_latest_updated_first() {
        let app = repository("acme", "app");
        let www = repository("acme", "www");

        assert_eq!(
            search_text(std::slice::from_ref(&app), "  "),
            "is:pr repo:acme/app sort:updated-desc"
        );
        assert_eq!(
            search_text(&[app.clone(), www], " hiring post "),
            "is:pr repo:acme/app repo:acme/www hiring post sort:updated-desc"
        );
        let body = search_body(&[app], "x", (20, Some("Y3Vyc29y"))).unwrap();
        assert_eq!(body["variables"]["first"], 20);
        assert_eq!(body["variables"]["after"], "Y3Vyc29y");
    }

    /// The fields of [`pull`], printed at `depth` tabs, as both queries select them.
    fn pull_fields(depth: usize) -> String {
        let tabs = "\t".repeat(depth);
        let fields = [
            "number",
            "title",
            "state",
            "isDraft",
            "url",
            "createdAt",
            "updatedAt",
            "headRefName",
            "baseRefName",
            "headRefOid",
            "additions",
            "deletions",
            "changedFiles",
        ];
        let mut lines: Vec<String> = fields
            .iter()
            .map(|field| format!("{tabs}{field}"))
            .collect();
        lines.push(format!(
            "{tabs}author {{\n{tabs}\tlogin\n{tabs}\tavatarUrl\n{tabs}}}"
        ));
        lines.push(format!(
            "{tabs}repository {{\n{tabs}\towner {{\n{tabs}\t\tlogin\n{tabs}\t}}\n{tabs}\tname\n{tabs}}}"
        ));
        lines.join("\n")
    }

    #[test]
    fn prints_the_pickers_search() {
        let query = search().print().unwrap();

        assert_eq!(
            query,
            format!(
                "query Search($q: String!, $first: Int!, $after: String) {{\n\
                 \tsearch(type: ISSUE, query: $q, first: $first, after: $after) {{\n\
                 \t\tpageInfo {{\n\t\t\thasNextPage\n\t\t\tendCursor\n\t\t}}\n\
                 \t\tnodes {{\n\
                 \t\t\t... on PullRequest {{\n{}\n\t\t\t}}\n\
                 \t\t}}\n\
                 \t}}\n\
                 }}",
                pull_fields(4)
            )
        );
    }

    #[test]
    fn asks_each_pull_request_under_its_alias_by_escaped_literals() {
        let body = details_body(&[("acme", "app", 118), ("acme", "w\"ww", 7)]).unwrap();

        let fields = pull_fields(3);
        assert_eq!(
            body["query"],
            format!(
                "query Pulls {{\n\
                 \tp0: repository(owner: \"acme\", name: \"app\") {{\n\
                 \t\tpullRequest(number: 118) {{\n{fields}\n\t\t}}\n\
                 \t}}\n\
                 \tp1: repository(owner: \"acme\", name: \"w\\\"ww\") {{\n\
                 \t\tpullRequest(number: 7) {{\n{fields}\n\t\t}}\n\
                 \t}}\n\
                 }}"
            )
        );
        assert_eq!(body.get("variables"), None);
        assert_eq!(
            details_body(&[]).unwrap_err(),
            "the query Pulls selects nothing"
        );
    }

    #[test]
    fn reads_a_page_of_the_orgs_pull_requests_only() {
        let repositories = [repository("acme", "app")];
        let answer = json!({ "data": { "search": {
            "pageInfo": { "hasNextPage": true, "endCursor": "Y3Vyc29y" },
            "nodes": [
                node("Acme", "App", 118, ("OPEN", false)),
                {},
                node("other", "app", 5, ("OPEN", false)),
                node("acme", "app", 117, ("OPEN", true)),
            ],
        } } });

        let page = read_search(&answer, &repositories).unwrap();

        let read: Vec<(u32, State)> = page.pulls.iter().map(|p| (p.number, p.state)).collect();
        assert_eq!(read, [(118, State::Open), (117, State::Draft)]);
        let first = page.pulls.first().unwrap();
        assert_eq!(first.repository_id, "acme-app");
        assert_eq!((first.owner.as_str(), first.name.as_str()), ("acme", "app"));
        assert_eq!(first.created_at, 1_793_361_600_000);
        assert_eq!(first.author.as_ref().unwrap().login, "jane");
        assert_eq!(page.next.as_deref(), Some("Y3Vyc29y"));
    }

    #[test]
    fn ends_the_pages_when_github_has_no_more() {
        let answer = json!({ "data": { "search": {
            "pageInfo": { "hasNextPage": false, "endCursor": "Y3Vyc29y" }, "nodes": [],
        } } });

        assert_eq!(read_search(&answer, &[]).unwrap().next, None);
    }

    #[test]
    fn reads_the_pull_requests_github_can_see_whatever_their_alias() {
        let repositories = [repository("acme", "app")];
        let answer = json!({
            "data": {
                "p0": { "pullRequest": node("acme", "app", 118, ("MERGED", false)) },
                "p1": { "pullRequest": null },
                "p2": null,
                "p3": { "pullRequest": node("acme", "app", 120, ("CLOSED", true)) },
            },
            "errors": [ { "type": "NOT_FOUND", "message": "Could not resolve to a PullRequest." } ],
        });

        let pulls = read_details(&answer, &repositories).unwrap();

        let read: Vec<(u32, State)> = pulls.iter().map(|p| (p.number, p.state)).collect();
        assert_eq!(read, [(118, State::Merged), (120, State::Closed)]);
    }

    #[test]
    fn says_githubs_error_when_it_answered_no_data() {
        let answer = json!({ "data": null, "errors": [ { "message": "Something went wrong" } ] });

        assert_eq!(
            read_details(&answer, &[]).unwrap_err(),
            "Something went wrong"
        );
        assert_eq!(
            read_search(&json!({}), &[]).unwrap_err(),
            "GitHub answered without the pull requests asked."
        );
    }
}
