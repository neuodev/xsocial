//! Chat (docs/chat.md), its routes: reading the org's conversations, entering one and what a
//! member hasn't read (conversation.rs), its channels made and changed (channels.rs), DMs opened
//! (direct.rs), the messages written in them (messages.rs), their reactions (reactions.rs) and
//! files (files.rs), following threads (threads.rs), and what each allows, pure (rules.rs). Every
//! route enters the org first (orgs.rs, `enter`), then the conversation: one the member doesn't
//! see is a 404.

pub mod channels;
pub mod conversation;
pub mod direct;
pub mod files;
pub mod messages;
pub mod reactions;
pub mod rules;
pub mod threads;
