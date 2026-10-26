//! The org's skills on this desktop (packages/core, `skills`): what the org teaches its agent to
//! do, each a folder with a SKILL.md, in the format of Anthropic's Agent Skills. How a skill is
//! read, one part per module, each pure, tested without a disk or a network:
//!
//! - [`frontmatter`]: the YAML at the head of a SKILL.md;
//! - [`manifest`]: what a SKILL.md says of itself, checked as the API checks it, and written for
//!   a skill made in the app;
//! - [`paths`]: the paths a skill may hold its files at, and the clutter left out;
//! - [`folder`]: a skill's files in memory, found by their SKILL.md, within a skill's limits;
//! - [`archive`]: a folder as the zip the API keeps, unpacked and packed, and an upload read;
//! - [`github`]: a folder of a public GitHub repository, fetched;
//! - [`mirror`]: the org's skills turned on, unpacked on this desktop for Claude Code to read;
//! - [`prompt`]: what the prompts say of them, and how to use one;
//! - [`sandbox`]: where the agent runs a skill's scripts, fenced in, and whether it can here;
//! - [`bundled`]: the skills the app brings itself, beside the org's (`github`).

pub mod archive;
pub mod bundled;
pub mod folder;
pub mod frontmatter;
pub mod github;
pub mod manifest;
pub mod mirror;
pub mod paths;
pub mod prompt;
pub mod sandbox;
