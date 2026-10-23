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

/// The kinds of image Claude reads, the only ones a message carries.
pub const IMAGE_TYPES: [&str; 4] = ["image/jpeg", "image/png", "image/gif", "image/webp"];

/// How long a chat's title is at most, in characters: enough to tell chats apart in a list.
const TITLE_CHARS: usize = 60;

/// A chat's title from its first message: its first line, at most [`TITLE_CHARS`] characters,
/// cut at a word with "…" when longer. Counts characters, not bytes, so Arabic is cut as fairly
/// as English.
///
/// | first message                                         | title                        |
/// | ----------------------------------------------------- | ---------------------------- |
/// | `Which leads posted today?`                           | `Which leads posted today?`  |
/// | `Rewrite my notes\nabout Jane, shorter`               | `Rewrite my notes`           |
/// | 80 characters of words                                | the words that fit, then `…` |
/// | one 80-character word                                 | its first 60 characters, `…` |
pub fn title(message: &str) -> String {
    let line = message.trim().lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(TITLE_CHARS).collect();
    let at_word = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(words, _)| words);
    format!("{}…", at_word.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_a_chat_by_the_start_of_its_first_message() {
        assert_eq!(
            title("  Which leads posted today?  "),
            "Which leads posted today?"
        );
        assert_eq!(
            title("Rewrite my notes\nabout Jane, shorter"),
            "Rewrite my notes"
        );
        let words = "word ".repeat(16);
        assert_eq!(title(&words), format!("{}…", "word ".repeat(12).trim_end()));
        let one = "a".repeat(80);
        assert_eq!(title(&one), format!("{}…", "a".repeat(60)));
        assert_eq!(
            title("مين من العملاء نزل بوست النهارده؟"),
            "مين من العملاء نزل بوست النهارده؟"
        );
    }
}
