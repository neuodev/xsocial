//! What a diff asks GitHub's REST API, and how it reads the answers: starting one (start.rs), a
//! pull request's head and base commits, and its changed files a page at a time, each with its
//! patch; its page drawing a file (content.rs), the file at one commit. Pure: the paths and the
//! reading are tested natively, without GitHub.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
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

/// Where a file is at commit `sha`, its path's parts percent-encoded, its slashes kept:
/// `/repos/acme/app/contents/web/a%20b.svg?ref=9f3c1d2`.
pub fn contents_path(owner: &str, name: &str, path: &str, sha: &str) -> String {
    format!("/repos/{owner}/{name}/contents/{}?ref={sha}", encoded(path))
}

/// Whether `text` names a commit as GitHub writes one: 7 to 40 lower-case hex digits, so nothing
/// else reaches the query it is put in.
///
///   "9f3c1d2" → true; a 40-digit SHA → true; "main", "9F3C1D2", "9f3c&x=1", "9f3c" → false
pub fn is_commit(text: &str) -> bool {
    (7..=40).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// `path` with every byte but a letter, a digit, `-`, `.`, `_`, `~` and `/` percent-encoded, as a
/// URL's path takes it: "web/a b#1.svg" → "web/a%20b%231.svg"; "é" (2 bytes) → "%C3%A9".
fn encoded(path: &str) -> String {
    path.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Why a file GitHub answered for can't be shown as text.
#[derive(Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Over GitHub's 1 MB, past which it gives no content.
    TooLarge,
    /// Not a file (a folder, a submodule), or its bytes no UTF-8 text (an image, a binary).
    NotText,
}

/// A file as GitHub's contents API answers it: its content in base64, wrapped every 60
/// characters; `encoding` "none" and no content past 1 MB.
#[derive(Deserialize)]
struct Contents {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    encoding: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

/// A file's text from GitHub's answer for it.
///
///   { "type": "file", "encoding": "base64", "content": "PHN2Zy8+\n" } → Ok("<svg/>")
///   { "type": "file", "encoding": "none", "content": "" }             → Err(TooLarge)
///   [ … ] (a folder), { "type": "submodule" }, PNG bytes               → Err(NotText)
pub fn read_contents(answer: &Value) -> Result<String, Unreadable> {
    let contents = Contents::deserialize(answer).map_err(|_| Unreadable::NotText)?;
    if contents.kind != "file" {
        return Err(Unreadable::NotText);
    }
    if contents.encoding.as_deref() != Some("base64") {
        return Err(Unreadable::TooLarge);
    }

    // Its base64 unwrapped (GitHub breaks it into lines), decoded, then read as UTF-8.
    let wrapped = contents.content.unwrap_or_default();
    let base64: String = wrapped.split_ascii_whitespace().collect();
    let bytes = STANDARD.decode(base64).map_err(|_| Unreadable::NotText)?;
    String::from_utf8(bytes).map_err(|_| Unreadable::NotText)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn asks_for_a_file_at_a_commit_its_path_encoded() {
        assert_eq!(
            contents_path("acme", "app", "web/a b#1.svg", "9f3c1d2"),
            "/repos/acme/app/contents/web/a%20b%231.svg?ref=9f3c1d2"
        );
        assert_eq!(encoded("é.md"), "%C3%A9.md");
    }

    #[test]
    fn takes_only_a_commit_as_github_writes_one() {
        assert!(is_commit("9f3c1d2"));
        assert!(is_commit(&"a".repeat(40)));
        for text in ["main", "9F3C1D2", "9f3c&x=1", "9f3c", &"a".repeat(41)] {
            assert!(!is_commit(text), "{text}");
        }
    }

    #[test]
    fn reads_a_files_text_from_its_base64() {
        let svg = json!({ "type": "file", "encoding": "base64", "content": "PHN2\nZy8+\n" });
        let large = json!({ "type": "file", "encoding": "none", "content": "" });
        let png = json!({ "type": "file", "encoding": "base64", "content": "iVBORw0KGgo=" });

        assert_eq!(read_contents(&svg), Ok("<svg/>".to_string()));
        assert_eq!(read_contents(&large), Err(Unreadable::TooLarge));
        assert_eq!(read_contents(&png), Err(Unreadable::NotText));
        assert_eq!(read_contents(&json!([])), Err(Unreadable::NotText));
        assert_eq!(
            read_contents(&json!({ "type": "submodule" })),
            Err(Unreadable::NotText)
        );
    }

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
