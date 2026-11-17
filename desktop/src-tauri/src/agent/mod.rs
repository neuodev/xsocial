//! Claude Code, run by the app as xsocial's agent: it writes the engagement proposals and answers
//! the chats. It runs on the user's own Claude plan, through the `claude` command they installed
//! and signed in to, so the app holds no Anthropic API key.
//!
//! Each run is one `claude -p` (print mode: answer once, then exit), shut off from everything
//! but what it is asked and what the user gave it to know them by:
//!
//! - no tools but the three that read (`--tools "Read,Grep,Glob"`), and those only when there
//!   is material about the user to read; no MCP servers but the app's own, in a chat
//!   (`--strict-mcp-config`). Claude Code lets them read only the folder it runs in and the
//!   folders added with `--add-dir`, and print mode refuses anything else rather than ask;
//! - none of the user's settings, hooks or CLAUDE.md files (`--setting-sources ""`, and run from
//!   the app's knowledge folder rather than a project);
//! - our own system prompt in place of Claude Code's coding one, read from a file
//!   (`--system-prompt-file`), as it can outgrow Windows' command line.
//!
//! Its parts, each in its own file:
//!
//! - `install`: finding `claude` on this computer, and whether it is signed in;
//! - `reading` and `engine`: the arguments giving it what it may read, its model and effort;
//! - `question`: one question with an answer matching a JSON Schema, which Claude Code checks,
//!   so it arrives as data (a proposal, a diff's notes);
//! - `chat`: one message of a chat with the agent, calling the app's tools as it answers;
//! - `events`: reading what Claude Code streams into what happened (a tool called, an answer);
//! - `conversation`: running `claude` itself, its prompt in, its lines out, under `watch`'s
//!   heartbeat, which stops it only once it goes quiet or works too long;
//! - `error`: why it did not answer, as the user reads it.
//!
//! What can be is pure (`install::claude_paths_to_try`, `question::question_arguments`,
//! `events::read_events`, `watch::Watch`), tested without running anything.

mod chat;
mod conversation;
mod engine;
mod error;
mod events;
mod install;
mod question;
mod reading;
mod watch;

pub use chat::{Reply, SERVER, Session, Turn, reply};
pub use error::Error;
pub use events::Event;
pub use install::{Setup, check_setup};
pub use question::{Request, ask, ask_watching};
pub use reading::Reading;
