//! The org's content (docs/content.md) that is ours rather than Publora's: its content tags, and
//! its ideas on their board of groups. One module per table, as the rest of models/; see
//! migrations/0017_ideas.sql.

pub mod comments;
pub mod groups;
pub mod ideas;
pub mod tags;
