//! Pull requests on the org's listed repositories (docs/pulls.md), linked to the issues they carry
//! out. GitHub is the source of truth on a PR: the API keeps only which issue links to which PR
//! (its repository and number), and reads each PR live from GitHub with the org's token, into a
//! [`Pull`]. These are the shapes it answers and the desktop reads, and the one rule both apply to
//! what a member pastes: [`Reference::parse`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::github::Name;
use crate::text_enum;

/// The most PRs one issue links to: an issue carried out by more is several issues.
pub const MAX_LINKS: usize = 20;

/// The longest search the picker sends GitHub, in characters (GitHub takes 256, qualifiers aside).
pub const MAX_SEARCH_CHARS: usize = 200;

/// Where a PR stands, as the window shows it: GitHub's `OPEN` is `draft` while it is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Open,
    Draft,
    Merged,
    Closed,
}

text_enum!(State {
    Open => "open",
    Draft => "draft",
    Merged => "merged",
    Closed => "closed",
});

/// Who opened a PR, as GitHub names them. In JSON:
/// `{ "login": "jane", "avatarUrl": "https://avatars.githubusercontent.com/u/1?v=4" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub login: String,
    pub avatar_url: String,
}

/// A pull request as GitHub has it now, on one of the org's repositories. In JSON:
///
/// ```json
/// { "repositoryId": "…", "owner": "acme", "name": "app", "number": 118,
///   "title": "Link issues to their pull requests", "state": "open",
///   "url": "https://github.com/acme/app/pull/118", "author": { "login": "jane", … },
///   "headRef": "feat/pulls", "baseRef": "main", "headSha": "9f3c…",
///   "additions": 412, "deletions": 37, "changedFiles": 14,
///   "createdAt": 1792000000000, "updatedAt": 1792003600000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pull {
    /// The org's repository it is on (`github::Repository`).
    pub repository_id: String,
    /// The repository's owner and name, as GitHub writes them.
    pub owner: String,
    pub name: String,
    pub number: u32,
    pub title: String,
    pub state: State,
    /// Its page on GitHub.
    pub url: String,
    /// Who opened it; `None` once their account is gone (GitHub's "ghost").
    pub author: Option<Author>,
    /// The branch it merges, and the one it merges into.
    pub head_ref: String,
    pub base_ref: String,
    /// The commit its branch is at.
    pub head_sha: String,
    /// Its lines added and removed, and its files changed.
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of the picker's PRs, latest updated first, and the cursor of the next (GitHub's own),
/// `None` after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pulls {
    pub pulls: Vec<Pull>,
    pub next: Option<String>,
}

/// An issue's link to a PR: which, who linked it and when, and the PR as GitHub has it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Linked {
    pub repository_id: String,
    pub owner: String,
    pub name: String,
    pub number: u32,
    /// The member who linked it.
    pub linked_by: String,
    pub linked_at: i64,
    /// The PR now; `None` when GitHub can't see it (deleted, or the token lost access), or
    /// couldn't be asked ([`Links::problem`] says why).
    pub pull: Option<Pull>,
}

/// An issue's PRs, in the order they were linked, and why GitHub couldn't be asked, if it
/// couldn't: "The org has no GitHub token yet: …". The links show either way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    pub pulls: Vec<Linked>,
    pub problem: Option<String>,
}

/// A pull request named as a member pastes it: its repository and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub repository: Name,
    pub number: u32,
}

impl Reference {
    /// The PR a reference or an address names; an error saying why for anything else.
    ///
    /// | text                                                    | repository | number |
    /// | ------------------------------------------------------- | ---------- | ------ |
    /// | `acme/app#118`                                          | `acme/app` | 118    |
    /// | ` https://github.com/acme/app/pull/118 `                | `acme/app` | 118    |
    /// | `github.com/acme/app/pull/118/files`                    | `acme/app` | 118    |
    /// | `https://github.com/acme/app/pull/118#issuecomment-9`   | `acme/app` | 118    |
    /// | `acme/app`, `https://github.com/acme/app/issues/5`      | refused             |
    /// | `acme/app#0`, `acme/app#12a`, `acme/app#+5`             | refused             |
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let wrong =
            || "name a pull request as acme/app#118 or by its address on github.com".to_string();

        // An address names the PR after "/pull/", ending at the next "/", "#" or "?"
        // ("…/pull/118/files" → "118"); a reference after its "#" ("acme/app#118" → "118").
        // An address is looked at first: its own "#" may start a comment's anchor.
        let (repository, number) = match text.split_once("/pull/") {
            Some((repository, rest)) => {
                let number = rest.split(['/', '#', '?']).next().unwrap_or_default();
                (repository, number)
            }
            None => text.split_once('#').ok_or_else(wrong)?,
        };

        let repository = Name::parse(repository)?;
        let number = number_of(number).ok_or_else(wrong)?;
        Ok(Self { repository, number })
    }

    /// As GitHub writes it: "acme/app#118".
    pub fn full_name(&self) -> String {
        format!("{}#{}", self.repository.full_name(), self.number)
    }
}

/// A PR's number from its digits, from 1: "118" → 118. `None` for "0", "", "12a", "+5" (which
/// Rust's own parsing takes) and anything past `u32`.
fn number_of(digits: &str) -> Option<u32> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|number| *number > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Option<(String, u32)> {
        Reference::parse(text)
            .ok()
            .map(|reference| (reference.repository.full_name(), reference.number))
    }

    #[test]
    fn reads_a_reference_or_an_address() {
        let app = |number| Some(("acme/app".to_string(), number));

        assert_eq!(parsed("acme/app#118"), app(118));
        assert_eq!(parsed(" https://github.com/acme/app/pull/118 "), app(118));
        assert_eq!(parsed("github.com/acme/app/pull/118/files"), app(118));
        assert_eq!(parsed("https://www.github.com/acme/app/pull/7?w=1"), app(7));
        assert_eq!(
            parsed("https://github.com/acme/app/pull/118#issuecomment-9"),
            app(118)
        );
    }

    #[test]
    fn refuses_what_names_no_pull_request() {
        for text in [
            "acme/app",
            "https://github.com/acme/app/issues/5",
            "acme/app#",
            "acme/app#0",
            "acme/app#12a",
            "acme/app#+5",
            "acme/app#99999999999",
            "-acme/app#1",
            "https://gitlab.com/acme/app/pull/1",
        ] {
            assert_eq!(parsed(text), None, "{text}");
        }
    }

    #[test]
    fn writes_a_reference_as_github_does() {
        let reference = Reference::parse("https://github.com/Acme/App/pull/9").unwrap();

        assert_eq!(reference.full_name(), "Acme/App#9");
    }

    #[test]
    fn says_where_a_pull_request_stands_in_kebab_case() {
        assert_eq!(serde_json::to_string(&State::Draft).unwrap(), r#""draft""#);
        assert_eq!(State::Merged.as_str(), "merged");
    }
}
