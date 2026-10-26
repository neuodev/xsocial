//! What the agent's prompt (src/assistant.rs) tells it of the org's GitHub repositories, the
//! source of truth on its product: each by its name and what it is, with the start of what to
//! know when reading it, and when to ask GitHub (the `query_github` tool, mcp/github.rs). About
//! 100 tokens a repository; `list_repositories` gives each one's context whole.

use xsocial_core::github::Repository;

use crate::prompt::{Section, render, section};

/// How much of a repository's context the prompt shows, in characters: its first lines, which
/// say the most; 20 repositories of 4,000 characters each would crowd out the rest.
const CONTEXT_SHOWN: usize = 300;

/// The prompt's section on `repositories`; none when the org lists none.
pub fn sections(repositories: &[Repository]) -> Vec<Box<dyn Section + '_>> {
    if repositories.is_empty() {
        return Vec::new();
    }
    vec![Box::new(Listed { repositories })]
}

section! {
    /// The org's repositories, and when and how to read them.
    pub struct Listed<'a> {
        title: "The org's GitHub repositories",
        body: "
            The org's product is made in these GitHub repositories: the source of truth on what
            it does, what shipped and what is planned. When the user asks about the product
            (what shipped last week, how a feature works, what to post about), read the github
            skill (under Skills) first, then look it up with query_github as it says rather
            than guessing or asking them, following what a repository's context says
            (list_repositories gives it whole). Say what you read (the pull requests, the
            release), linking to it.
            GitHub is only read: you can't change anything there.

            {repositories}
        ",
        repositories: &'a [Repository] => render::list(line, "(none)"),
    }
}

/// A repository as the prompt lists it, its context's start after its description:
/// `- **acme/app**: The desktop app and API. Features ship as PRs merged into main.`; a
/// context over [`CONTEXT_SHOWN`] characters cut with "…".
fn line(repository: &Repository) -> String {
    let context = repository
        .context
        .as_ref()
        .map(|context| format!(" {}", render::clip(CONTEXT_SHOWN)(context)))
        .unwrap_or_default();
    format!(
        "- **{}/{}**: {}{context}",
        repository.owner, repository.name, repository.description
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(name: &str, context: Option<&str>) -> Repository {
        Repository {
            id: name.to_string(),
            owner: "acme".to_string(),
            name: name.to_string(),
            description: "The desktop app and API.".to_string(),
            context: context.map(str::to_string),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn lists_each_repository_by_its_name_what_it_is_and_its_contexts_start() {
        let repositories = [
            repository("app", Some("Features ship as PRs merged into main.")),
            repository("www", None),
        ];

        let sections = sections(&repositories);

        assert_eq!(sections.len(), 1);
        let text = sections.first().unwrap().render();
        assert!(text.starts_with("# The org's GitHub repositories\n\nThe org's product"));
        assert!(text.ends_with(
            "- **acme/app**: The desktop app and API. Features ship as PRs merged into main.\n\
             - **acme/www**: The desktop app and API."
        ));
    }

    #[test]
    fn shows_only_the_start_of_a_long_context() {
        let long = "x".repeat(CONTEXT_SHOWN + 1);

        let shown = line(&repository("app", Some(&long)));

        assert!(shown.ends_with(&format!("{}…", "x".repeat(CONTEXT_SHOWN))));
    }

    #[test]
    fn has_no_section_without_a_repository() {
        assert!(sections(&[]).is_empty());
    }
}
