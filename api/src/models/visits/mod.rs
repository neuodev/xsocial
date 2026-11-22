//! The LinkedIn pages each member's account viewed (docs/visits.md, §4;
//! migrations/0068_visits.sql): the visits themselves (visit.rs). The limits they are weighed
//! against are fixed by plan, in core, so no table holds them.

pub mod visit;
