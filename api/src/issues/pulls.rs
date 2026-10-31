//! The pull requests carrying out the org's issues (docs/pulls.md, routes.rs): the picker's
//! search of the listed repositories' PRs, and each issue's links to its PRs, which any member
//! makes and removes. Only the link is kept (models/issues/pulls.rs); each PR is read live from
//! GitHub with the org's token (crate::github, `ask`), through the documents of github.rs.
//!
//! ```text
//! GET    /v1/orgs/<org>/pulls?search=&repository=&cursor=&limit=     a page, latest updated first
//! GET    /v1/orgs/<org>/issues/<id or number>/pulls                  its PRs, live
//! POST   /v1/orgs/<org>/issues/<id or number>/pulls  { "url": "acme/app#118" }             → 201
//!                                       or { "repositoryId": "…", "number": 118 }          → 201
//! DELETE /v1/orgs/<org>/issues/<id or number>/pulls/<repository id>/<number>
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::github::Repository;
use xsocial_core::pulls::{Linked, Links, MAX_LINKS, MAX_SEARCH_CHARS, Pull, Pulls, Reference};

use super::github::{details_body, read_details, read_search, search_body};
use super::issue::found;
use crate::Call;
use crate::github::ask;
use crate::http::{self, Refusal, sentence};
use crate::models::issues::pulls::{Link, Refused};
use crate::orgs;

/// A page of the picker's PRs when no `limit` is given, and the most one holds.
const DEFAULT_PAGE: usize = 20;
const MAX_PAGE: usize = 50;

/// `POST /v1/orgs/<org>/issues/<id or number>/pulls`: the PR, by its reference or address
/// (`url`), or by the org's repository and its number.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewLink {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    repository_id: Option<String>,
    #[serde(default)]
    number: Option<u32>,
}

/// `GET /v1/orgs/<org>/pulls`: a page of the PRs of the org's repositories (or of the one
/// `repository` names) matching `search`, latest updated first, from GitHub's `cursor`. None,
/// without asking GitHub, while the org lists no repository. A 400 for a search over
/// [`MAX_SEARCH_CHARS`], a page past [`MAX_PAGE`] or a repository not the org's; a 409 while it
/// has no token; a 502 when GitHub refused.
pub async fn search(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;

    // What is asked: the words, at most so many, and the page.
    let search = http::query(request, "search")?;
    let search = search.as_deref().map(str::trim).unwrap_or_default();
    if search.chars().count() > MAX_SEARCH_CHARS {
        return Err(Refusal::bad_request(format!(
            "A search is at most {MAX_SEARCH_CHARS} characters."
        )));
    }
    let limit = page_size(http::query(request, "limit")?.as_deref())?;
    let cursor = http::query(request, "cursor")?;

    // The repositories searched: all the org's, or the one asked for.
    let repositories = searched(call, org, http::query(request, "repository")?.as_deref()).await?;
    if repositories.is_empty() {
        let none = Pulls {
            pulls: Vec::new(),
            next: None,
        };
        return Ok(http::json(200, &none)?);
    }

    // Asked of GitHub, and read: a query that won't print is ours to fix (a 500), never the
    // member's.
    let body = search_body(&repositories, search, (limit, cursor.as_deref()))
        .map_err(Refusal::internal)?;
    let answer = ask(call, org, &body).await?;
    let page = read_search(&answer, &repositories)
        .map_err(|problem| Refusal::new(502, format!("GitHub couldn't search: {problem}")))?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/issues/<id or number>/pulls`: the issue's PRs, in the order they were
/// linked, each as GitHub has it now, in one query. The links show even when GitHub can't be
/// asked (no token, a refusal), each without its PR, with why (`problem`). A 404 for no such
/// issue.
pub async fn list(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    let links = call.db.issue_pulls().list(org, &issue.id).await?;
    if links.is_empty() {
        let none = Links {
            pulls: Vec::new(),
            problem: None,
        };
        return Ok(http::json(200, &none)?);
    }

    // Every linked PR, asked at once; what GitHub couldn't answer kept as the problem.
    let repositories = call.db.repositories().list(org).await?;
    let asked: Vec<(&str, &str, u32)> = links
        .iter()
        .map(|link| (link.owner.as_str(), link.name.as_str(), link.number))
        .collect();
    let (pulls, problem) = match read(call, org, &asked, &repositories).await {
        Ok(pulls) => (pulls, None),
        Err(refusal) => (Vec::new(), Some(refusal.message)),
    };

    // Each link with its PR, found by its repository and number.
    let pulls = links
        .into_iter()
        .map(|link| {
            let pull = pulls
                .iter()
                .find(|pull| pull.repository_id == link.repository_id && pull.number == link.number)
                .cloned();
            linked(link, pull)
        })
        .collect();
    Ok(http::json(200, &Links { pulls, problem })?)
}

/// `POST /v1/orgs/<org>/issues/<id or number>/pulls`: links the issue to a PR of one of the org's
/// repositories, which GitHub must have; the link, with the PR. A 400 for a PR named neither
/// way, on a repository the org doesn't list, or GitHub doesn't have; a 409 for one linked
/// already or an issue with [`MAX_LINKS`]; a 409 while the org has no token.
pub async fn link(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    let asked: NewLink = http::body(request).await?;
    let (repository, number) = named(call, org, &asked).await?;
    let full_name = format!("{}/{}", repository.owner, repository.name);

    // GitHub must have it, as the org's token sees it.
    let wanted = [(repository.owner.as_str(), repository.name.as_str(), number)];
    let pull = read(call, org, &wanted, std::slice::from_ref(&repository))
        .await?
        .into_iter()
        .find(|pull| pull.number == number)
        .ok_or_else(|| {
            Refusal::bad_request(format!(
                "{full_name} has no pull request #{number} the org's GitHub token can see."
            ))
        })?;

    let added = call
        .db
        .issue_pulls()
        .add(
            org,
            (&issue.id, &repository.id, number),
            (&entered.user, call.now),
        )
        .await?;
    match added {
        Ok(()) => {
            let link = Link {
                repository_id: repository.id,
                owner: repository.owner,
                name: repository.name,
                number,
                created_by: entered.user,
                created_at: call.now,
            };
            Ok(http::json(201, &linked(link, Some(pull)))?)
        }
        Err(Refused::Linked) => Err(Refusal::new(
            409,
            format!(
                "{full_name}#{number} is linked to #{} already.",
                issue.number
            ),
        )),
        Err(Refused::Full) => Err(Refusal::new(
            409,
            format!("An issue links to at most {MAX_LINKS} pull requests; unlink one first."),
        )),
    }
}

/// `DELETE /v1/orgs/<org>/issues/<id or number>/pulls/<repository id>/<number>`: unlinks the PR
/// from the issue; a 404 for no such issue or link.
pub async fn unlink(
    org: &str,
    key: &str,
    (repository, number): (&str, &str),
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    let number: u32 = number.parse().map_err(|_| Refusal::not_found())?;
    let removed = call
        .db
        .issue_pulls()
        .remove(org, (&issue.id, repository, number))
        .await?;
    if !removed {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// The PRs `asked` names, as GitHub has them now on `repositories`: those it can't see are
/// simply missing. A 409 while the org has no token; a 502 when GitHub refused or answered
/// without them.
async fn read(
    call: &Call<'_>,
    org: &str,
    asked: &[(&str, &str, u32)],
    repositories: &[Repository],
) -> Result<Vec<Pull>, Refusal> {
    let body = details_body(asked).map_err(Refusal::internal)?;
    let answer = ask(call, org, &body).await?;
    read_details(&answer, repositories)
        .map_err(|problem| Refusal::new(502, format!("GitHub couldn't be read: {problem}")))
}

/// The org's repository and the PR's number a new link names, by its `url` or by the repository
/// and number, never both; a 400 saying why when it names none of the org's.
///
/// | asked                                     | result                                 |
/// | ----------------------------------------- | -------------------------------------- |
/// | `{ "url": "acme/app#118" }`               | acme/app, 118                          |
/// | `{ "repositoryId": "…", "number": 118 }`  | that repository, 118                   |
/// | `{ "url": "acme/www#1" }`, www not listed | "acme/www isn't one of the org's …"    |
/// | `{}`, or both                             | "Name the pull request by its url, …"  |
async fn named(call: &Call<'_>, org: &str, asked: &NewLink) -> Result<(Repository, u32), Refusal> {
    let repositories = call.db.repositories().list(org).await?;
    match (&asked.url, &asked.repository_id, asked.number) {
        // A reference or address: its repository found among the org's by name, whatever its case.
        (Some(url), None, None) => {
            let reference = Reference::parse(url)
                .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
            let named = &reference.repository;
            let repository = repositories
                .into_iter()
                .find(|repository| {
                    repository.owner.eq_ignore_ascii_case(&named.owner)
                        && repository.name.eq_ignore_ascii_case(&named.name)
                })
                .ok_or_else(|| {
                    Refusal::bad_request(format!(
                        "{} isn't one of the org's repositories: an admin lists it in Settings, \
                         under GitHub.",
                        named.full_name()
                    ))
                })?;
            Ok((repository, reference.number))
        }

        // The org's repository by its id, and a number from 1.
        (None, Some(id), Some(number)) if number > 0 => {
            let repository = repositories
                .into_iter()
                .find(|repository| repository.id == *id)
                .ok_or_else(|| Refusal::bad_request("No such repository."))?;
            Ok((repository, number))
        }

        _ => Err(Refusal::bad_request(
            "Name the pull request by its url (acme/app#118), or by its repositoryId and number.",
        )),
    }
}

/// The repositories a search covers: all the org's, or the one `repository` names (its id); a
/// 400 for one not the org's.
async fn searched(
    call: &Call<'_>,
    org: &str,
    repository: Option<&str>,
) -> Result<Vec<Repository>, Refusal> {
    let repositories = call.db.repositories().list(org).await?;
    let Some(id) = repository else {
        return Ok(repositories);
    };
    let one: Vec<Repository> = repositories
        .into_iter()
        .filter(|repository| repository.id == id)
        .collect();
    if one.is_empty() {
        return Err(Refusal::bad_request("No such repository."));
    }
    Ok(one)
}

/// A page's size from `limit`: [`DEFAULT_PAGE`] when not given, else 1 to [`MAX_PAGE`], or a 400.
///
/// | limit  | size      |
/// | ------ | --------- |
/// | none   | 20        |
/// | `"50"` | 50        |
/// | `"0"`, `"51"`, `"x"` | a 400 |
fn page_size(limit: Option<&str>) -> Result<usize, Refusal> {
    let Some(limit) = limit else {
        return Ok(DEFAULT_PAGE);
    };
    limit
        .parse::<usize>()
        .ok()
        .filter(|size| (1..=MAX_PAGE).contains(size))
        .ok_or_else(|| Refusal::bad_request(format!("A page holds 1 to {MAX_PAGE} pull requests.")))
}

/// A link as answered, with its PR as GitHub has it now (`None` when it can't be seen).
fn linked(link: Link, pull: Option<Pull>) -> Linked {
    Linked {
        repository_id: link.repository_id,
        owner: link.owner,
        name: link.name,
        number: link.number,
        linked_by: link.created_by,
        linked_at: link.created_at,
        pull,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_a_page_of_pull_requests() {
        assert_eq!(page_size(None), Ok(20));
        assert_eq!(page_size(Some("50")), Ok(50));
        for limit in ["0", "51", "x", "-1"] {
            assert_eq!(page_size(Some(limit)).unwrap_err().status, 400, "{limit}");
        }
    }

    #[test]
    fn reads_a_new_link_named_either_way() {
        let read = |body: &str| serde_json::from_str::<NewLink>(body);

        let url = read(r#"{ "url": "acme/app#118" }"#).unwrap();
        assert_eq!(url.url.as_deref(), Some("acme/app#118"));
        let ids = read(r#"{ "repositoryId": "r", "number": 118 }"#).unwrap();
        assert_eq!(
            (ids.repository_id.as_deref(), ids.number),
            (Some("r"), Some(118))
        );
        assert!(read(r#"{ "url": "acme/app#118", "issue": 4 }"#).is_err());
    }
}
