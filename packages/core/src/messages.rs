//! The messages of a chat with the Xsocial agent: what the user wrote, what the agent answered,
//! why it could not answer when it could not, and every tool it called while answering.

use crate::text_enum;

/// Who a message is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    /// The agent's answer.
    Claude,
    /// Why the agent could not answer the message before it, in the app's words.
    Error,
    /// A tool the agent called while answering; its text is the tool's name.
    Tool,
}

text_enum!(Role {
    User => "user",
    Claude => "claude",
    Error => "error",
    Tool => "tool",
});

/// Where a tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

text_enum!(ToolStatus {
    Running => "running",
    Done => "done",
    Failed => "failed",
});
