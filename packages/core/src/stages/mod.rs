//! Where each lead stands in the cycle from the first comment to a customer (docs/warm.md), the
//! same on the API, which stores each lead's stage, and the desktop, which collects by it:
//!
//! - [`stage::Stage`], the stages, and what the rule reads of a lead: its owner's connection
//!   ([`connection`]), the members' marks ([`mark`]), and how it and its owner stand, signals and
//!   comments included ([`relationship`]);
//! - [`rule::StageRule`], the org's numbers, and [`staged::decide_stage`], the rule deciding a lead's
//!   stage from them, with its [`reason::Reason`];
//! - [`collection`], which leads a run checks first by their stage: every lead but the
//!   abandoned ones is checked, the stages before the connection first and cold ones last.
//!
//! It reads no clock: the time is passed in, so each rule is a test.

pub mod collection;
pub mod connection;
pub mod mark;
pub mod reason;
pub mod relationship;
pub mod rule;
pub mod stage;
pub mod staged;
