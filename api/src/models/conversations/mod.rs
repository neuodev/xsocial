//! Chat (docs/chat.md): the org's conversations, channels and DMs (conversation.rs), who is in
//! each and how far they read (members.rs), the messages written in them (messages.rs), their
//! reactions (reactions.rs), files (files.rs) and mentions (mentions.rs), who follows each thread
//! (followers.rs), and what a member hasn't read yet (unread.rs).

pub mod conversation;
pub mod files;
pub mod followers;
pub mod members;
pub mod mentions;
pub mod messages;
pub mod reactions;
pub mod unread;
