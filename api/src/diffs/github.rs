//! What starting a diff asks GitHub's REST API (start.rs), and how it reads the answers: a pull
//! request's head and base commits, and its changed files a page at a time, each with its patch.
//! Pure: the paths and the reading are tested natively, without GitHub.

use serde::Deserialize;
use serde_json::Value;
use xsocial_core::diffs::File;

/// How many files GitHub lists a page: its most.
pub const PAGE: usize = 100;

/// The most pages read: GitHub lists at most 3,000 files of a pull request (core's `MAX_FILES`).
pub const MAX_PAGES: usize = 30;

/// Where a pull request is: `/repos/acme/app/pulls/118`.
pub fn pull_path(owner: &str, name: &str, number: u32) -> String {
    format!("/repos/{owner}/{name}/pulls/{number}")
}

/// Where page `page` (from 1) of a pull request's files is:
/// `/repos/acme/app/pulls/118/files?per_page=100&page=2`.
pub fn files_path(owner: &str, name: &str, number: u32, page: usize) -> String {
    format!(
        "{}/files?per_page={PAGE}&page={page}",
        pull_path(owner, name, number)
    )
}

/// A pull request's head and base commits, from GitHub's answer for it:
/// `{ "head": { "sha": "9f3c…" }, "base": { "sha": "1d5f…" }, … }` → ("9f3c…", "1d5f…"); `None`
/// for an answer without them.
pub fn read_pull(answer: &Value) -> Option<(String, String)> {
    let sha = |side: &str| {
        answer
            .pointer(&format!("/{side}/sha"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    Some((sha("head")?, sha("base")?))
}

/// A changed file as GitHub's files API lists it.
#[derive(Deserialize)]
struct Listed {
    filename: String,
    status: String,
    additions: u32,
    deletions: u32,
    #[serde(default)]
    patch: Option<String>,
    #[serde(default)]
    previous_filename: Option<String>,
}

/// The files of one page of GitHub's answer, a list of them, as a diff keeps them: its
/// `filename` the path, its `previous_filename` the path it had. Why it can't be read otherwise.
///
///   [{ "filename": "a.rs", "status": "renamed", "additions": 1, "deletions": 0,
///      "previous_filename": "b.rs" }] → [File { path: "a.rs", previous: Some("b.rs"), … }]
pub fn read_files(answer: &Value) -> Result<Vec<File>, String> {
    let listed: Vec<Listed> = Vec::<Listed>::deserialize(answer)
        .map_err(|error| format!("GitHub listed the files in a shape it never does: {error}"))?;
    let files = listed
        .into_iter()
        .map(|file| File {
            path: file.filename,
            status: file.status,
            additions: file.additions,
            deletions: file.deletions,
            patch: file.patch,
            previous: file.previous_filename,
        })
        .collect();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn asks_for_a_pull_request_and_its_files_a_page_at_a_time() {
        assert_eq!(pull_path("acme", "app", 118), "/repos/acme/app/pulls/118");
        assert_eq!(
            files_path("acme", "app", 118, 2),
            "/repos/acme/app/pulls/118/files?per_page=100&page=2"
        );
    }

    #[test]
    fn reads_a_pull_requests_head_and_base() {
        let answer =
            json!({ "number": 118, "head": { "sha": "9f3c1d2" }, "base": { "sha": "1d5fe91" } });

        assert_eq!(
            read_pull(&answer),
            Some(("9f3c1d2".to_string(), "1d5fe91".to_string()))
        );
        assert_eq!(read_pull(&json!({ "head": { "sha": "9f3c1d2" } })), None);
    }

    #[test]
    fn reads_a_page_of_changed_files_with_their_patches() {
        let answer = json!([
            { "filename": "api/src/lib.rs", "status": "modified", "additions": 12, "deletions": 3,
              "changes": 15, "patch": "@@ -1 +1 @@\n-a\n+b", "sha": "x", "blob_url": "y" },
            { "filename": "a.rs", "status": "renamed", "additions": 0, "deletions": 0,
              "previous_filename": "b.rs" },
            { "filename": "logo.png", "status": "added", "additions": 0, "deletions": 0 },
        ]);

        let files = read_files(&answer).unwrap();

        assert_eq!(files.len(), 3);
        let first = files.first().unwrap();
        assert_eq!(
            (first.path.as_str(), first.additions),
            ("api/src/lib.rs", 12)
        );
        assert_eq!(first.patch.as_deref(), Some("@@ -1 +1 @@\n-a\n+b"));
        assert_eq!(files[1].previous.as_deref(), Some("b.rs"));
        assert_eq!(files[2].patch, None, "a binary file has none");
        assert!(read_files(&json!({ "message": "Not Found" })).is_err());
    }
}
