//! Issues (docs/issues.md): the org's pieces of work, with where each stands (status.rs), how
//! urgent it is (priority.rs), its labels (label.rs) and the sub-issues under it (tree.rs); the
//! shape the API answers and the desktop reads (issue.rs), their comments' (comment.rs) and the
//! projects they belong to (project.rs).

pub mod comment;
pub mod issue;
pub mod label;
pub mod priority;
pub mod project;
pub mod status;
pub mod tree;
