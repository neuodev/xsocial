//! Where each lead stands in the cycle from the first comment to a customer (docs/warm.md, §6;
//! migrations/0072_stages.sql): how the lead and its owner stand, read for core's rule
//! (relationship.rs); each member's connection with it (connection.rs) and the members' marks
//! (mark.rs); its stage as decided, with every move between stages (stage.rs), and that history
//! read back (history.rs).

pub mod connection;
pub mod history;
pub mod mark;
pub mod relationship;
pub mod stage;
