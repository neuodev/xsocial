//! The org's strategy and each member's (docs/strategy.md): the one source of what Xsocial
//! writes, on the org's channels and on each member's, posts and comments alike. The shapes the
//! API keeps and the desktop reads, the same on both sides, one part per module, and the pure
//! rules over them:
//!
//! - [`org`] and [`member`]: the two strategies, made of [`pillars`], [`voice`], [`style`] and
//!   [`examples`], which both have;
//! - [`check`]: each field's limits, checked by the API on every save;
//! - [`brief`]: the org's and a member's merged for one writing task, the org's above, which
//!   every writer's prompt is made from;
//! - [`lint`]: what a text misses of its brief that a program can tell, the same in the API, on
//!   the desktop and in the composer;
//! - [`versions`]: a strategy as the API answers it, with the version it is, and its history.
//!
//! Guardrails and latitude are planned for later (docs/strategy.md, §12).

pub mod brief;
pub mod check;
pub mod examples;
pub mod lint;
pub mod member;
pub mod org;
pub mod pillars;
pub mod style;
pub mod versions;
pub mod voice;

#[cfg(test)]
pub(crate) mod ledgerly;
