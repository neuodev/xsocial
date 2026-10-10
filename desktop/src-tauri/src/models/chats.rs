//! Chats with the Xsocial agent: conversations about whatever the user wants, each in one Claude
//! Code session that keeps its memory. Their messages are in `models::messages`.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};

/// How long a chat's title is at most, in characters: enough to tell chats apart in a list.
const TITLE_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    /// The start of its first message; `None` until the user writes in it.
    pub title: Option<String>,
    pub created_at: i64,
    /// When its last message was written.
    pub updated_at: i64,
}

impl Chat {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            title: row.get("title")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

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

pub struct Chats<'a> {
    db: &'a Database,
}

impl<'a> Chats<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Starts a new, empty chat.
    pub fn start(&self) -> rusqlite::Result<Chat> {
        let time = now();
        self.db.connection().query_row(
            "INSERT INTO chats (id, created_at, updated_at) VALUES (?1, ?2, ?2) RETURNING *",
            params![new_id(), time],
            Chat::from_row,
        )
    }

    /// The chats, the latest written in first.
    pub fn list(&self) -> rusqlite::Result<Vec<Chat>> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM chats ORDER BY updated_at DESC, rowid DESC")?;
        let rows = statement.query_map([], Chat::from_row)?;
        rows.collect()
    }

    /// The chat with this id; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Chat>> {
        self.db
            .connection()
            .query_row("SELECT * FROM chats WHERE id = ?1", [id], Chat::from_row)
            .optional()
    }

    /// Notes that a message was just written in a chat: it moves to the top of the list, and
    /// takes its title from the message if it has none yet.
    pub fn touch(&self, id: &str, message: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE chats SET updated_at = ?2, title = coalesce(title, ?3) WHERE id = ?1",
            params![id, now(), title(message)],
        )?;
        Ok(())
    }

    /// The Claude Code session a chat runs in; `None` until the user first writes in it, or for
    /// an unknown id.
    pub fn session(&self, id: &str) -> rusqlite::Result<Option<String>> {
        self.db
            .connection()
            .query_row("SELECT session_id FROM chats WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map(Option::flatten)
    }

    /// Records the Claude Code session a chat runs in.
    pub fn set_session(&self, id: &str, session_id: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE chats SET session_id = ?2 WHERE id = ?1",
            params![id, session_id],
        )?;
        Ok(())
    }

    /// Deletes a chat and its messages. False for an unknown id. Its Claude Code session stays
    /// in Claude Code's own history.
    pub fn delete(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self
            .db
            .connection()
            .execute("DELETE FROM chats WHERE id = ?1", [id])?;
        Ok(changed == 1)
    }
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

    #[test]
    fn lists_chats_latest_written_first() {
        let db = Database::open_in_memory().unwrap();
        let older = db.chats().start().unwrap();
        let newer = db.chats().start().unwrap();
        // Times set by hand: both chats start within the same millisecond.
        let written = |id: &str, at: i64| {
            db.connection()
                .execute(
                    "UPDATE chats SET updated_at = ?2 WHERE id = ?1",
                    params![id, at],
                )
                .unwrap();
        };
        written(&older.id, 2_000);
        written(&newer.id, 1_000);

        let ids: Vec<String> = db
            .chats()
            .list()
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();

        assert_eq!(ids, [older.id, newer.id]);
    }

    #[test]
    fn touching_moves_a_chat_up_and_keeps_its_first_title() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap();
        assert_eq!(chat.title, None);

        db.chats()
            .touch(&chat.id, "Which leads posted today?")
            .unwrap();
        db.chats().touch(&chat.id, "And yesterday?").unwrap();

        let touched = db.chats().get(&chat.id).unwrap().unwrap();
        assert_eq!(touched.title.as_deref(), Some("Which leads posted today?"));
        assert!(touched.updated_at >= chat.updated_at);
    }

    #[test]
    fn remembers_its_session_and_deletes() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap();
        assert_eq!(db.chats().session(&chat.id).unwrap(), None);

        db.chats().set_session(&chat.id, "s-1").unwrap();

        assert_eq!(
            db.chats().session(&chat.id).unwrap().as_deref(),
            Some("s-1")
        );
        assert!(db.chats().delete(&chat.id).unwrap());
        assert!(!db.chats().delete(&chat.id).unwrap());
        assert_eq!(db.chats().get(&chat.id).unwrap(), None);
    }
}
