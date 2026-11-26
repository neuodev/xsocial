//! Chat (docs/chat.md): the org's members talking to each other in channels (`#sales`), direct
//! messages and threads. The code says "conversation" for a channel or a DM, as Slack's own API
//! does, since `channels` (Publora's accounts) and `messages` (the agent's chats) are taken.
//!
//! What the API and the desktop share of it:
//!
//! - what a conversation is (kind.rs) and who sees a channel (access.rs);
//! - a channel's name, made from what a member typed (name.rs);
//! - the one key a DM is found by (direct.rs);
//! - the mentions a message's text holds (mentions.rs);
//! - a conversation (conversation.rs) and a message (message.rs) as the API answers them;
//! - what travels on the socket to the org's Durable Object, and back (live.rs);
//! - what a member hasn't read yet (unread.rs).

pub mod access;
pub mod conversation;
pub mod direct;
pub mod kind;
pub mod live;
pub mod mentions;
pub mod message;
pub mod name;
pub mod unread;
