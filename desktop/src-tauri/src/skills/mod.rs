//! The org's skills on this desktop (packages/core, `skills`): what the org teaches its agent to
//! do, each a folder with a SKILL.md, in the format of Anthropic's Agent Skills. How a skill is
//! read, one part per module, each pure, tested without a disk or a network:
//!
//! - [`frontmatter`]: the YAML at the head of a SKILL.md;
//! - [`manifest`]: what a SKILL.md says of itself, checked as the API checks it, and written for
//!   a skill made in the app;
//! - [`paths`]: the paths a skill may hold its files at, and the clutter left out;
//! - [`folder`]: a skill's files in memory, found by their SKILL.md, within a skill's limits;
//! - [`archive`]: a folder as the zip the API keeps, unpacked and packed.

pub mod archive;
pub mod folder;
pub mod frontmatter;
pub mod manifest;
pub mod paths;
