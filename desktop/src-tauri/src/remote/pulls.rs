//! The pull requests carrying out the org's issues, on the API (api/src/issues/pulls.rs,
//! docs/pulls.md): the picker's search of the org's listed repositories, and each issue's links
//! to its PRs, which any member makes and removes. The API reads each PR live from GitHub with the
//! org's token, which never reaches this desktop. The answers are packages/core's (`pulls`); what
//! the app sends is here ([`PullFilter`], [`PullNamed`]), the shapes the window's commands and the
//! MCP tools take too. An issue is named by its id or its number ("42").

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::pulls::{Linked, Links, Pulls};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

/// Which PRs the picker searches. In JSON: `{ "search": "hiring", "repositoryId": "…" }`; `{}`
/// for every PR of every listed repository, latest updated first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PullFilter {
    /// Words the PRs hold (GitHub's search), up to 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// Only this repository's PRs (an id from list_repositories); every listed one's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_id: Option<String>,
}

/// A PR to link, named one of two ways, as the API takes it. In JSON:
/// `{ "url": "acme/app#118" }`, `{ "url": "https://github.com/acme/app/pull/118" }`, or
/// `{ "repositoryId": "…", "number": 118 }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PullNamed {
    /// Its reference ("acme/app#118") or its address on github.com; leave out the other two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The org's repository it is on (an id from list_repositories), with its `number`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_id: Option<String>,
    /// Its number on that repository: 118 for acme/app#118.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}

impl Remote {
    /// Up to `limit` PRs of the org's repositories that `filter` keeps, latest updated first,
    /// from GitHub's `cursor` on (the previous page's `next`). None while the org lists no
    /// repository; refused while it has no GitHub token.
    pub async fn search_pulls(
        &self,
        filter: &PullFilter,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<Pulls, Error> {
        self.get(&query(
            "/pulls",
            &[
                ("search", filter.search.clone()),
                ("repository", filter.repository_id.clone()),
                ("cursor", cursor.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The issue `key`'s PRs, in the order they were linked, each as GitHub has it now (`problem`
    /// says why, when GitHub couldn't be asked); `None` when there is no such issue.
    pub async fn issue_pulls(&self, key: &str) -> Result<Option<Links>, Error> {
        self.maybe(&format!("/issues/{}/pulls", segment(key))).await
    }

    /// Links the issue `key` to the PR `pull` names, which GitHub must have; the link, with the PR.
    /// Refused for a repository the org doesn't list, a PR GitHub doesn't have, or one linked.
    pub async fn link_pull(&self, key: &str, pull: &PullNamed) -> Result<Linked, Error> {
        let path = format!("/issues/{}/pulls", segment(key));
        self.post(&path, json!(pull)).await
    }

    /// Unlinks PR `number` of the org's repository `repository` (its id) from the issue `key`;
    /// whether it was linked.
    pub async fn unlink_pull(
        &self,
        key: &str,
        repository: &str,
        number: u32,
    ) -> Result<bool, Error> {
        let path = format!(
            "/issues/{}/pulls/{}/{number}",
            segment(key),
            segment(repository)
        );
        self.removed(&path).await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use xsocial_core::pulls::State;

    use super::*;
    use crate::remote::github::Said;
    use crate::remote::issues::NewIssue;
    use crate::remote::tests::Test;

    /// A PR as GitHub answers it: `acme/<name>#<number>`, open.
    fn node(name: &str, number: u32) -> Value {
        json!({
            "number": number, "title": format!("PR {number}"), "state": "OPEN", "isDraft": false,
            "url": format!("https://github.com/acme/{name}/pull/{number}"),
            "createdAt": "2026-10-30T12:00:00Z", "updatedAt": "2026-10-30T13:00:00Z",
            "author": { "login": "jane", "avatarUrl": "https://avatars.githubusercontent.com/u/1" },
            "headRefName": "feat/pulls", "baseRefName": "main", "headRefOid": "9f3c",
            "additions": 412, "deletions": 37, "changedFiles": 14,
            "repository": { "owner": { "login": "acme" }, "name": name },
        })
    }

    // A member searches the org's PRs, links an issue to two by each way of naming one, lists
    // them in the order linked, and unlinks one; GitHub is the API's stand-in, answering for the
    // org's own token.
    #[tokio::test]
    async fn searches_links_and_unlinks_an_issues_pull_requests() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", crate::cloud::Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();

        // The org's token, and its two repositories, as an admin sets them in Settings.
        let token = format!("github_pat_{}", as_jane.org());
        as_jane.set_secret("github-token", &token).await.unwrap();
        let said = || Said {
            description: "x",
            context: None,
        };
        let app = as_jane.add_repository("acme/app", said()).await.unwrap();
        let www = as_jane.add_repository("acme/www", said()).await.unwrap();
        let github = &xsocial_testing::shared().github;
        github.answer(
            &token,
            "query Pulls",
            json!({ "data": {
                "p0": { "pullRequest": node("app", 118) },
                "p1": { "pullRequest": node("www", 7) },
            } }),
        );
        github.answer(
            &token,
            "query Search",
            json!({ "data": { "search": {
                "pageInfo": { "hasNextPage": false, "endCursor": null },
                "nodes": [node("app", 118)],
            } } }),
        );

        let filter = PullFilter {
            search: Some("hiring".to_string()),
            ..PullFilter::default()
        };
        let page = as_omar.search_pulls(&filter, None, 20).await.unwrap();
        let found: Vec<u32> = page.pulls.iter().map(|pull| pull.number).collect();
        assert_eq!(found, [118]);
        assert_eq!(page.next, None);

        let issue = as_omar
            .add_issue(&NewIssue {
                title: "Link issues to their pull requests".to_string(),
                ..NewIssue::default()
            })
            .await
            .unwrap();
        let key = issue.number.to_string();
        let by_url = PullNamed {
            url: Some("https://github.com/acme/app/pull/118".to_string()),
            ..PullNamed::default()
        };
        let linked = as_omar.link_pull(&key, &by_url).await.unwrap();
        assert_eq!(linked.repository_id, app.id);
        assert_eq!(linked.pull.map(|pull| pull.state), Some(State::Open));
        let by_ids = PullNamed {
            repository_id: Some(www.id.clone()),
            number: Some(7),
            ..PullNamed::default()
        };
        as_jane.link_pull(&issue.id, &by_ids).await.unwrap();
        assert!(
            as_omar.link_pull(&key, &by_url).await.is_err(),
            "linked already"
        );

        let links = as_jane.issue_pulls(&key).await.unwrap().unwrap();
        let numbers: Vec<u32> = links.pulls.iter().map(|link| link.number).collect();
        assert_eq!(numbers, [118, 7], "in the order linked");
        assert_eq!(links.problem, None);

        assert!(as_omar.unlink_pull(&key, &app.id, 118).await.unwrap());
        assert!(!as_omar.unlink_pull(&key, &app.id, 118).await.unwrap());
        let left = as_omar.issue_pulls(&key).await.unwrap().unwrap();
        assert_eq!(left.pulls.len(), 1);
        assert!(as_omar.issue_pulls("999").await.unwrap().is_none());
    }

    #[test]
    fn sends_a_pull_request_named_only_as_given() {
        let by_url = PullNamed {
            url: Some("acme/app#118".to_string()),
            ..PullNamed::default()
        };

        assert_eq!(json!(by_url), json!({ "url": "acme/app#118" }));
        assert!(serde_json::from_value::<PullNamed>(json!({ "url": "x", "issue": 1 })).is_err());
    }
}
