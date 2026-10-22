//! The values of a member's settings that are enums. Which settings exist, and where each is
//! kept, stays on the desktop (src/models/settings.rs) until the settings are split between the
//! org, its members and each device (docs/cloud.md).

use crate::text_enum;

/// The Claude model the AI engine answers with, by its full name, which Claude Code takes as
/// `--model` and which pins the version, unlike an alias such as "sonnet".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Model {
    /// Fast and able: the default.
    #[default]
    Sonnet,
    /// The most capable of the 5.5 models, slower and heavier on the user's plan.
    Opus,
    /// The most capable of all.
    Fable,
    /// The fastest and lightest.
    Haiku,
}

text_enum!(Model {
    Sonnet => "claude-sonnet-5-5",
    Opus => "claude-opus-5-5",
    Fable => "claude-fable-5-1",
    Haiku => "claude-haiku-5-5",
});

/// How much the AI engine thinks before it answers, as Claude Code takes `--effort`: more is
/// slower and heavier on the user's plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effort {
    Low,
    Medium,
    #[default]
    High,
    Xhigh,
    Max,
}

text_enum!(Effort {
    Low => "low",
    Medium => "medium",
    High => "high",
    Xhigh => "xhigh",
    Max => "max",
});
