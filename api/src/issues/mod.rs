//! The org's issues (docs/issues.md), their routes: the issues (issue.rs), their labels
//! (labels.rs), and what those take, pure (rules.rs). All of it the org's: any member reads and
//! changes any of it, once in the org (orgs.rs, `enter`; a 404 for anyone outside it).

pub mod issue;
pub mod labels;
pub mod rules;
