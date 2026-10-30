//! A pull request's changed files in the order to read them (docs/pulls.md): starting a diff
//! (start.rs), with what it asks GitHub's REST API (github.rs), reading the diffs (read.rs),
//! building one under a fenced lease (build.rs), and where each one's files are kept in R2
//! (snapshot.rs).

pub mod build;
pub mod github;
pub mod read;
pub mod snapshot;
pub mod start;
