//! A pull request's diffs on the API (api/src/diffs/, docs/pulls.md): each one build of the PR's
//! changed files at one head commit, ordered by the repository's layers with why each changed.
//! Any member starts one and reads them; a desktop of the member who started one builds it
//! under a fenced lease (the differ, differ/run.rs): it leases it, says it still builds it, and
//! answers it or says why it couldn't. The answers are packages/core's (`diffs`).
//!
//! A write under a lease the desktop no longer holds is refused (a 409), saying why: a member
//! started over, another desktop took over, it was answered already. Those come back as the
//! API's words, apart from the app's errors, for the differ to stop at once and drop its work.

use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use xsocial_core::diffs::{Content, Diff, Diffs, Group, Leased, PullFiles, Snapshot, Viewed};

use crate::cloud::{Refused, segment};
use crate::remote::{Remote, query};
use crate::state::Error;

/// What came of answering a diff with Claude's groups.
#[derive(Debug)]
pub enum Answered {
    /// Kept, in the layers' order: the diff is built (read it again for its groups).
    Built,
    /// Refused by core's `check` (a 400), with the first problem found: "`api/src/lib.rs` is
    /// placed in no layer".
    Refused(String),
    /// The lease no longer holds (a 409), with why: drop the work.
    Fenced(String),
}

/// The heartbeat's answer: until when the desktop holds the diff now.
#[derive(Deserialize)]
struct Until {
    until: i64,
}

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

    /// The files of diff `id` this member marked viewed, whose change is still the one marked;
    /// `None` when there is no such diff.
    pub async fn diff_views(&self, id: &str) -> Result<Option<Viewed>, Error> {
        self.maybe(&format!("/diffs/{}/views", segment(id))).await
    }

    /// Marks the files of diff `id` at `paths` viewed by this member, or unmarks them: what
    /// reads viewed after. Refused for a path the diff doesn't hold.
    pub async fn mark_diff_views(
        &self,
        id: &str,
        paths: &[String],
        viewed: bool,
    ) -> Result<Viewed, Error> {
        let path = format!("/diffs/{}/views", segment(id));
        self.put(&path, json!({ "paths": paths, "viewed": viewed }))
            .await
    }

    /// The file at `path` of the org's repository `repository` at commit `commit` (its SHA): its
    /// text, or none where the commit has no such file; `None` for no such repository. Refused
    /// for a file too large or not text, or a ref that isn't a SHA.
    ///
    ///   ("r1", "web/logo.svg", "1d5fe91")
    ///     → GET /repositories/r1/contents?path=web%2Flogo.svg&ref=1d5fe91
    pub async fn repository_content(
        &self,
        repository: &str,
        path: &str,
        commit: &str,
    ) -> Result<Option<Content>, Error> {
        let at = format!("/repositories/{}/contents", segment(repository));
        let pairs = [
            ("path", Some(path.to_string())),
            ("ref", Some(commit.to_string())),
        ];
        self.maybe(&query(&at, &pairs)).await
    }

    /// The files of PR `number` of the org's repository `repository` as GitHub lists them now,
    /// before any diff orders them, with the commits read; `None` for no such repository.
    /// Refused for a PR GitHub doesn't have, or while the org has no GitHub token.
    pub async fn pull_files(
        &self,
        repository: &str,
        number: u32,
    ) -> Result<Option<PullFiles>, Error> {
        let at = format!("/repositories/{}/pulls/{number}/files", segment(repository));
        self.maybe(&at).await
    }

    /// Leases the oldest diff this member started that a desktop may build, to this desktop,
    /// named `device` as members see it ("Ahmed's MacBook"): the lease, until when, and the
    /// diff; `None` when none waits.
    pub async fn lease_diff(&self, device: &str) -> Result<Option<Leased>, Error> {
        self.post_or_nothing("/diffs/lease", json!({ "device": device }))
            .await
    }

    /// Says this desktop still builds diff `id` under `lease`: until when it holds it now, or the
    /// API's word for why it no longer does.
    pub async fn renew_diff(&self, id: &str, lease: &str) -> Result<Result<i64, String>, Error> {
        let path = format!("/diffs/{}/lease", segment(id));
        let renewed: Result<Until, String> = self.attempt(&path, json!({ "lease": lease })).await?;
        Ok(renewed.map(|until| until.until))
    }

    /// Answers diff `id`, built under `lease`, with Claude's `groups`: built, refused with the
    /// problem `check` found, or fenced.
    pub async fn answer_diff(
        &self,
        id: &str,
        lease: &str,
        groups: &[Group],
    ) -> Result<Answered, Error> {
        let path = format!("/diffs/{}/answer", segment(id));
        let body = json!({ "lease": lease, "groups": groups });

        // The API's own refusal kept, as a 400 and a 409 each mean something to the differ.
        let answer: Result<Diff, Refused> =
            self.checked(self.call(Method::POST, &path, Some(body)).await);
        match answer {
            Ok(_) => Ok(Answered::Built),
            Err(Refused::Said(problem)) => Ok(Answered::Refused(problem)),
            Err(Refused::Conflict(why)) => Ok(Answered::Fenced(why)),
            Err(refused) => Err(Error(refused.message().to_string())),
        }
    }

    /// Fails diff `id`, built under `lease`, saying why: the diff, failed, or the API's word for
    /// why this desktop no longer holds it.
    pub async fn fail_diff(
        &self,
        id: &str,
        lease: &str,
        error: &str,
    ) -> Result<Result<Diff, String>, Error> {
        let path = format!("/diffs/{}/fail", segment(id));
        self.attempt(&path, json!({ "lease": lease, "error": error }))
            .await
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
    use xsocial_core::diffs::{Placed, Status};
    use xsocial_core::layers::{Layer, NewLayer};

    use super::*;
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

    // Her desktop builds her diff: leased, held by its heartbeat, an answer leaving a file out
    // refused with the problem, the whole one kept in the layers' order; a second, failed, is
    // fenced after.
    #[tokio::test]
    async fn leases_answers_and_fails_a_diff() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();

        // The org's token, its repository and two layers, as an admin sets them in Settings.
        let token = format!("github_pat_{}", as_jane.org());
        as_jane.set_secret("github-token", &token).await.unwrap();
        let said = Said {
            description: "x",
            context: None,
        };
        let app = as_jane.add_repository("acme/app", said).await.unwrap();
        let layer = |name: &str| NewLayer {
            id: None,
            name: name.to_string(),
            description: "x".to_string(),
        };
        let layers = as_jane
            .set_repository_layers(&app.id, &[layer("Schema"), layer("UI")])
            .await
            .unwrap()
            .unwrap();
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

        // Leased to this desktop, then held by its heartbeat.
        let leased = as_jane.lease_diff("Jane's MacBook").await.unwrap().unwrap();
        assert_eq!(leased.diff.status, Status::Building);
        assert_eq!(as_jane.lease_diff("Jane's iMac").await.unwrap(), None);
        let until = as_jane
            .renew_diff(&started.id, &leased.lease)
            .await
            .unwrap();
        assert!(until.is_ok_and(|until| until >= leased.until));

        // An answer leaving the migration out, then the whole one, the page in UI given first.
        let group = |layer: &Layer, path: &str| Group {
            layer: Some(layer.id.clone()),
            files: vec![Placed {
                path: path.to_string(),
                why: "Changes it.".to_string(),
            }],
        };
        let (schema, ui) = (&layers[0], &layers[1]);
        let short = [group(ui, "web/page.tsx")];
        let refused = as_jane.answer_diff(&started.id, &leased.lease, &short);
        assert!(matches!(
            refused.await.unwrap(),
            Answered::Refused(problem) if problem == "`db/0047.sql` is placed in no layer"
        ));
        let whole = [group(ui, "web/page.tsx"), group(schema, "db/0047.sql")];
        let built = as_jane.answer_diff(&started.id, &leased.lease, &whole);
        assert!(matches!(built.await.unwrap(), Answered::Built));
        let built = as_jane.diff(&started.id).await.unwrap().unwrap();
        assert_eq!(built.status, Status::Built);
        let order: Vec<Option<&str>> = built
            .groups
            .iter()
            .flatten()
            .map(|group| group.layer.as_deref())
            .collect();
        assert_eq!(order, [Some(schema.id.as_str()), Some(ui.id.as_str())]);

        // A second diff, failed; its lease no longer holds after.
        let again = as_jane.start_diff(&app.id, 118).await.unwrap();
        let leased = as_jane.lease_diff("Jane's MacBook").await.unwrap().unwrap();
        assert_eq!(leased.diff.id, again.id);
        let failed = as_jane
            .fail_diff(&again.id, &leased.lease, "Claude timed out")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(failed.status, Status::Failed);
        let fenced = as_jane.renew_diff(&again.id, &leased.lease).await.unwrap();
        assert_eq!(
            fenced,
            Err("This diff failed already: Claude timed out".to_string())
        );
    }
}
