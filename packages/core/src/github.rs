//! The org's GitHub repositories, which its agent reads as the source of truth on its product
//! (what shipped, what is planned): each one named as GitHub names it, `acme/app`, with what it
//! is and what to know when reading it, read with the org's GitHub token (its secret
//! `github-token`, kept by the API).
//!
//! A listed repository is a [`Repository`], as the API answers it and the desktop reads it. The
//! rules here are pure, so the API and the desktop read one the same way: [`Name::parse`] for
//! the name or address an admin pastes, [`check_text`] for what they say of it,
//! [`check_github_token`] for the token.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A repository the org lists, as the API answers it:
///
/// ```json
/// { "id": "…", "owner": "acme", "name": "app", "description": "The desktop app and API",
///   "context": "Features ship as PRs merged into main.", "createdAt": 1791000000000,
///   "updatedAt": 1791000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: String,
    /// Its owner on GitHub, a user or an organization, in the case it was given: "acme".
    pub owner: String,
    /// Its name on GitHub, in the case it was given: "app".
    pub name: String,
    /// What it is: "The desktop app and API".
    pub description: String,
    /// What to know when reading it (where features land, what to skip); `None` for nothing.
    pub context: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The org's repositories, by owner and name. Never paged: there are at most
/// [`MAX_REPOSITORIES`], and every prompt of the agent names them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Repositories {
    pub repositories: Vec<Repository>,
}

/// The most repositories an org lists: every prompt of its agent names each one, with what it is.
pub const MAX_REPOSITORIES: usize = 20;

/// The longest description of a repository, in characters: a line, "The desktop app and API".
pub const MAX_DESCRIPTION_CHARS: usize = 300;

/// The longest context of a repository, in characters: a few paragraphs on how to read it.
pub const MAX_CONTEXT_CHARS: usize = 4_000;

/// The longest owner GitHub allows (a user or an organization): 39 characters.
const MAX_OWNER_CHARS: usize = 39;

/// The longest repository name GitHub allows: 100 characters.
const MAX_NAME_CHARS: usize = 100;

/// A repository's name on GitHub, its owner's and its own, in the case they were given:
/// `acme/app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub owner: String,
    pub name: String,
}

impl Name {
    /// The repository a name or an address names, as an admin copies it from GitHub: its owner
    /// and name, whatever follows them in the address (a folder, a pull request). An error saying
    /// why for anything else.
    ///
    /// | text                                          | owner  | name          |
    /// | --------------------------------------------- | ------ | ------------- |
    /// | `acme/app`                                    | `acme` | `app`         |
    /// | ` https://github.com/acme/app `               | `acme` | `app`         |
    /// | `github.com/acme/app.git`                     | `acme` | `app`         |
    /// | `https://www.github.com/acme/app/pull/12`     | `acme` | `app`         |
    /// | `git@github.com:acme/app.git`                 | `acme` | `app`         |
    /// | `acme`, `https://gitlab.com/acme/app`         | refused                |
    /// | `-acme/app`, `acme/app name`, `acme/..`       | refused                |
    pub fn parse(text: &str) -> Result<Self, String> {
        let path = path_of(text.trim()).ok_or_else(|| {
            "name a repository as owner/name (acme/app) or by its address on github.com".to_string()
        })?;

        // The owner and the name are the path's first two parts; a `.git` the clone address ends
        // with is not part of the name: "acme/app.git/" → "acme", "app".
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
            return Err("name a repository as owner/name: acme/app".to_string());
        };
        let name = name.strip_suffix(".git").unwrap_or(name);

        if let Some(problem) = owner_problem(owner).or_else(|| name_problem(name)) {
            return Err(problem.to_string());
        }
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    /// As GitHub writes it, and the agent asks for it: "acme/app".
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// The path after GitHub's host in an address, or the text itself when it is no address; `None`
/// for an address of another host.
///
/// | text                                  | path                |
/// | ------------------------------------- | ------------------- |
/// | `acme/app`                            | `acme/app`          |
/// | `https://github.com/acme/app/pull/12` | `acme/app/pull/12`  |
/// | `http://www.github.com/acme/app`      | `acme/app`          |
/// | `git@github.com:acme/app.git`         | `acme/app.git`      |
/// | `https://gitlab.com/acme/app`         | `None`              |
fn path_of(text: &str) -> Option<&str> {
    // An SSH clone address names the path after a colon: "git@github.com:acme/app.git".
    if let Some(path) = text.strip_prefix("git@github.com:") {
        return Some(path);
    }

    // A web address loses its scheme, then must be GitHub's, with or without "www.". A text
    // naming no host ("acme/app") is the path itself, unless its first part is a host of
    // another site ("gitlab.com/acme/app").
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    let host_and_path = rest.unwrap_or(text);
    let unprefixed = host_and_path.strip_prefix("www.").unwrap_or(host_and_path);
    if let Some(path) = unprefixed.strip_prefix("github.com/") {
        return Some(path);
    }
    let first = host_and_path.split('/').next().unwrap_or_default();
    let names_a_host = rest.is_some() || first.contains('.');
    (!names_a_host).then_some(text)
}

/// Why GitHub has no user or organization of this name, or `None`: 1 to 39 letters, digits and
/// hyphens, neither first nor last. "acme-labs" → `None`; "-acme", "acme_labs" → a problem.
fn owner_problem(owner: &str) -> Option<&'static str> {
    let allowed = owner
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-');
    if !allowed || owner.len() > MAX_OWNER_CHARS || owner.starts_with('-') || owner.ends_with('-') {
        return Some(
            "a repository's owner is 1 to 39 letters, digits and hyphens, neither first nor last",
        );
    }
    None
}

/// Why GitHub has no repository of this name, or `None`: 1 to 100 letters, digits, `.`, `-` and
/// `_`, but neither `.` nor `..`. "app.js" → `None`; "my app", ".." → a problem.
fn name_problem(name: &str) -> Option<&'static str> {
    let allowed = name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_'));
    if !allowed || name.is_empty() || name.len() > MAX_NAME_CHARS || name == "." || name == ".." {
        return Some(
            "a repository's name is 1 to 100 letters, digits, dots, hyphens and underscores",
        );
    }
    None
}

/// Why a repository can't be described so, or `None` when it can. Both are trimmed first, as
/// they are stored; the description is needed (the agent reads it to pick a repository), the
/// context is not.
///
/// | description                 | context                     | result                         |
/// | --------------------------- | --------------------------- | ------------------------------ |
/// | `"The desktop app and API"` | `None`                      | `None`                         |
/// | `"The app"`                 | `Some("Features ship as…")` | `None`                         |
/// | `"  "`                      | any                         | "a repository needs a description…" |
/// | 301 characters              | any                         | "…at most 300 characters…"     |
/// | any                         | 4,001 characters            | "…at most 4000 characters…"    |
pub fn check_text(description: &str, context: Option<&str>) -> Option<String> {
    let description = description.trim();
    if description.is_empty() {
        return Some(
            "a repository needs a description: what it is, for the agent to know when to read it"
                .to_string(),
        );
    }
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Some(format!(
            "a repository's description is at most {MAX_DESCRIPTION_CHARS} characters; say more \
             in its context"
        ));
    }
    let context = context.map(str::trim).unwrap_or_default();
    if context.chars().count() > MAX_CONTEXT_CHARS {
        return Some(format!(
            "a repository's context is at most {MAX_CONTEXT_CHARS} characters"
        ));
    }
    None
}

/// Why a GitHub token is plainly something else, or `None` when it may be one. GitHub's tokens
/// have changed shape over the years (`ghp_…`, `github_pat_…`, 40 hex digits before 2021), so
/// only what is no token at all is refused; GitHub itself tells whether one works.
///
/// | token                              | result                             |
/// | ---------------------------------- | ---------------------------------- |
/// | `github_pat_11ABCDEFG0…`           | `None`                             |
/// | `https://github.com/settings/tokens` | "that looks like a link…"        |
/// | `ghp_abc def`                      | "a GitHub token has no spaces…"    |
pub fn check_github_token(token: &str) -> Option<&'static str> {
    let token = token.trim();
    if token.contains("://") || token.starts_with("github.com") {
        return Some("that looks like a link, not a GitHub token");
    }
    if token.chars().any(char::is_whitespace) {
        return Some("a GitHub token has no spaces in it");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Result<String, String> {
        Name::parse(text).map(|name| name.full_name())
    }

    #[test]
    fn reads_a_repository_from_its_name_or_any_of_its_addresses() {
        for text in [
            "acme/app",
            " acme/app ",
            "https://github.com/acme/app",
            "http://www.github.com/acme/app/",
            "github.com/acme/app.git",
            "https://github.com/acme/app/pull/12",
            "https://github.com/acme/app/tree/main/docs",
            "git@github.com:acme/app.git",
        ] {
            assert_eq!(parsed(text).as_deref(), Ok("acme/app"), "{text}");
        }
        assert_eq!(
            parsed("Acme-Labs/App.js").as_deref(),
            Ok("Acme-Labs/App.js"),
            "in its case"
        );
    }

    #[test]
    fn refuses_what_names_no_repository_on_github() {
        for text in [
            "",
            "acme",
            "https://github.com/acme",
            "https://gitlab.com/acme/app",
            "gitlab.com/acme/app",
            "-acme/app",
            "acme-/app",
            "acme_labs/app",
            &format!("{}/app", "a".repeat(40)),
            "acme/my app",
            "acme/..",
            &format!("acme/{}", "a".repeat(101)),
        ] {
            assert!(parsed(text).is_err(), "{text}");
        }
    }

    #[test]
    fn takes_a_description_and_an_optional_context_within_their_lengths() {
        assert_eq!(check_text("The desktop app and API", None), None);
        assert_eq!(
            check_text(&"é".repeat(300), Some(&"é".repeat(4_000))),
            None,
            "characters, not bytes"
        );
        assert!(
            check_text("  ", None)
                .unwrap()
                .starts_with("a repository needs a description")
        );
        assert!(
            check_text(&"x".repeat(301), None)
                .unwrap()
                .contains("at most 300")
        );
        assert!(
            check_text("x", Some(&"x".repeat(4_001)))
                .unwrap()
                .contains("at most 4000")
        );
    }

    #[test]
    fn refuses_only_what_is_plainly_no_github_token() {
        assert_eq!(check_github_token(" github_pat_11ABCDEFG0abc "), None);
        assert_eq!(
            check_github_token("ghp_16C7e42F292c6912E7710c838347Ae178B4a"),
            None
        );
        assert!(check_github_token("https://github.com/settings/tokens").is_some());
        assert!(check_github_token("ghp_abc def").is_some());
    }
}
