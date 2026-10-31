//! The org's issues (docs/issues.md), their routes: the issues (issue.rs), their labels
//! (labels.rs), the comments on them (comments.rs), the projects they belong to (projects.rs),
//! the pull requests carrying them out (pulls.rs, docs/pulls.md, with what it asks GitHub:
//! github.rs), and what those take, pure (rules.rs). All of it the org's: any member reads and
//! changes any of it, once in the org (orgs.rs, `enter`; a 404 for anyone outside it), but a
//! comment, which only its writer edits.

pub mod comments;
pub mod github;
pub mod issue;
pub mod labels;
pub mod projects;
pub mod pulls;
pub mod rules;
