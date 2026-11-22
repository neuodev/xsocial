//! The LinkedIn pages each member's account viewed, and the limits they are weighed against
//! (docs/visits.md, §4; migrations/0068_visits.sql): the visits themselves (visit.rs), and the
//! limits an org set for each LinkedIn plan (limits.rs).

pub mod limits;
pub mod visit;
