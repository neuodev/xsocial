//! A pull request's diffs on the API (api/src/diffs/, docs/pulls.md): each one build of the PR's
//! changed files at one head commit, ordered by the repository's layers with why each changed.
//! Any member starts one and reads them; a desktop of the member who started one builds it
//! under a fenced lease (the differ). The answers are packages/core's (`diffs`).

use serde_json::json;
use xsocial_core::diffs::{Diff, Diffs, Snapshot};

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

impl Remote {
    /// Starts a diff of PR `number` of the org's repository `repository` (its id), at its head
    /// now, superseding the one under way, if one is: the diff, waiting for one of this member's
    /// desktops. Refused for a PR GitHub doesn't have, or while the org has no GitHub token.
    pub async fn start_diff(&self, repository: &str, number: u32) -> Result<Diff, Error> {
        self.post(&pull_path(repository, number), json!({})).await
    }

    /// The latest diffs of PR `number` of the org's repository `repository`, newest first: the
    /// one under way, if one is, then those before it. `None` for no such repository.
    pub async fn pull_diffs(&self, repository: &str, number: u32) -> Result<Option<Diffs>, Error> {
        self.maybe(&pull_path(repository, number)).await
    }

    /// The org's diff `id`; `None` when there is none.
    pub async fn diff(&self, id: &str) -> Result<Option<Diff>, Error> {
        self.maybe(&format!("/diffs/{}", segment(id))).await
    }

    /// The files diff `id` reads, as GitHub listed them when it started; `None` when there is no
    /// such diff. Refused for one superseded, whose files went as a member started over.
    pub async fn diff_files(&self, id: &str) -> Result<Option<Snapshot>, Error> {
        self.maybe(&format!("/diffs/{}/files", segment(id))).await
    }
}

/// The diffs of PR `number` of the org's repository `repository`:
/// "/repositories/<id>/pulls/118/diffs".
fn pull_path(repository: &str, number: u32) -> String {
    format!("/repositories/{}/pulls/{number}/diffs", segment(repository))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use xsocial_core::diffs::Status;

    use crate::remote::github::Said;
    use crate::remote::tests::Test;

    // A member starts a diff of a PR, reads it, its PR's diffs and its files; starting over
    // supersedes it, its files gone. GitHub is the API's stand-in, answering for the org's own
    // token.
    #[tokio::test]
    async fn starts_and_reads_a_pull_requests_diffs() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();

        // The org's token and its repository, as an admin sets them in Settings.
        let token = format!("github_pat_{}", as_jane.org());
        as_jane.set_secret("github-token", &token).await.unwrap();
        let said = Said {
            description: "x",
            context: None,
        };
        let app = as_jane.add_repository("acme/app", said).await.unwrap();

        // GitHub's acme/app#118: two files.
        let github = &xsocial_testing::shared().github;
        github.answer(
            &token,
            "GET /repos/acme/app/pulls/118",
            json!({ "head": { "sha": "9f3c1d2" }, "base": { "sha": "1d5fe91" } }),
        );
        github.answer(
            &token,
            "GET /repos/acme/app/pulls/118/files?per_page=100&page=1",
            json!([
                { "filename": "web/page.tsx", "status": "modified", "additions": 3, "deletions": 1 },
                { "filename": "db/0047.sql", "status": "added", "additions": 9, "deletions": 0 },
            ]),
        );

        let started = as_jane.start_diff(&app.id, 118).await.unwrap();
        assert_eq!(started.status, Status::Waiting);
        assert_eq!(
            as_jane.diff(&started.id).await.unwrap(),
            Some(started.clone())
        );
        let files = as_jane.diff_files(&started.id).await.unwrap().unwrap();
        let paths: Vec<&str> = files.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["web/page.tsx", "db/0047.sql"]);

        // Starting over: the new one first, the old one superseded, its files gone.
        let again = as_jane.start_diff(&app.id, 118).await.unwrap();
        let listed = as_jane.pull_diffs(&app.id, 118).await.unwrap().unwrap();
        let ids: Vec<&str> = listed.diffs.iter().map(|diff| diff.id.as_str()).collect();
        assert_eq!(ids, [again.id.as_str(), started.id.as_str()]);
        assert!(as_jane.diff_files(&started.id).await.is_err());
        assert_eq!(as_jane.diff("not-one").await.unwrap(), None);
    }
}
