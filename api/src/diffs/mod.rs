//! A pull request's changed files in the order to read them (docs/pulls.md): its files as GitHub
//! lists them before any diff (current.rs), starting a diff (start.rs), with what it asks
//! GitHub's REST API (github.rs), reading the diffs (read.rs), building one under a fenced lease
//! (build.rs), where each one's files are kept in R2 (snapshot.rs), the files each member marked
//! viewed (views.rs), and a repository's file at a commit, drawn before and after (content.rs).

pub mod build;
pub mod content;
pub mod current;
pub mod github;
pub mod read;
pub mod snapshot;
pub mod start;
pub mod views;
