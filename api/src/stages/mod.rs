//! Each lead's stage in the cycle from the first comment to a customer (docs/warm.md): deciding
//! and saving it (refresh.rs); the routes recording a lead's connection with a member's account
//! (connections.rs) and a member's marks on it (marks.rs); and the one answering a lead's stage,
//! with why, its connections, marks and history (lead.rs).

pub mod connections;
pub mod lead;
pub mod marks;
pub mod refresh;
