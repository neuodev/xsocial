//! The messages of a chat with the Xsocial agent (`models::chats`): what the user wrote, what
//! Claude answered, and why Claude could not answer when it could not.

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::text_enum;

/// Who a message is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Claude,
    /// Why Claude could not answer the message before it, in the app's words.
    Error,
}

text_enum!(Role {
    User => "user",
    Claude => "claude",
    Error => "error",
});

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    pub text: String,
    pub created_at: i64,
}

impl Message {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            chat_id: row.get("chat_id")?,
            role: row.get("role")?,
            text: row.get("text")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// What tells the user Claude's answer was lost, when the app closed while Claude was answering.
pub const INTERRUPTED: &str = "Xsocial closed before Claude answered. Send your message again.";

pub struct Messages<'a> {
    db: &'a Database,
}

impl<'a> Messages<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Adds a message to a chat, its text trimmed, and moves the chat to the top of the list
    /// (titling it, if this is its first message). `None` when the text is empty once trimmed:
    /// there is nothing to say.
    pub fn add(&self, chat_id: &str, role: Role, text: &str) -> rusqlite::Result<Option<Message>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let message = self.db.connection().query_row(
            "INSERT INTO messages (id, chat_id, role, text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5) RETURNING *",
            params![new_id(), chat_id, role, text, now()],
            Message::from_row,
        )?;
        self.db.chats().touch(chat_id, text)?;
        Ok(Some(message))
    }

    /// A chat's messages, oldest first.
    pub fn for_chat(&self, chat_id: &str) -> rusqlite::Result<Vec<Message>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM messages WHERE chat_id = ?1 ORDER BY created_at, rowid")?;
        let rows = statement.query_map([chat_id], Message::from_row)?;
        rows.collect()
    }

    /// Answers, with [`INTERRUPTED`], every chat whose last message is still the user's. Called
    /// at launch: Claude was answering those when the app quit, and its answer is lost. Returns
    /// how many it answered.
    ///
    /// For example, a chat ending "user: which leads posted?" gets an error message after it;
    /// one ending with Claude's answer is left as it is.
    pub fn answer_interrupted(&self) -> rusqlite::Result<usize> {
        let waiting: Vec<String> = {
            let connection = self.db.connection();
            let mut statement = connection.prepare(
                "SELECT last.chat_id FROM messages AS last
                 WHERE last.role = 'user'
                   AND last.rowid = (SELECT max(rowid) FROM messages
                                     WHERE chat_id = last.chat_id)",
            )?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for chat_id in &waiting {
            self.add(chat_id, Role::Error, INTERRUPTED)?;
        }
        Ok(waiting.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(db: &Database, chat_id: &str) -> Vec<(Role, String)> {
        db.messages()
            .for_chat(chat_id)
            .unwrap()
            .into_iter()
            .map(|message| (message.role, message.text))
            .collect()
    }

    #[test]
    fn keeps_each_chat_apart_in_order_and_skips_empty_messages() {
        let db = Database::open_in_memory().unwrap();
        let one = db.chats().start().unwrap().id;
        let two = db.chats().start().unwrap().id;

        db.messages()
            .add(&one, Role::User, "  Which leads posted? ")
            .unwrap();
        db.messages()
            .add(&two, Role::User, "Tidy Jane's notes")
            .unwrap();
        db.messages()
            .add(&one, Role::Claude, "Mohamed did.")
            .unwrap();
        assert_eq!(db.messages().add(&one, Role::User, "   ").unwrap(), None);

        assert_eq!(
            texts(&db, &one),
            [
                (Role::User, "Which leads posted?".to_string()),
                (Role::Claude, "Mohamed did.".to_string())
            ]
        );
        assert_eq!(
            texts(&db, &two),
            [(Role::User, "Tidy Jane's notes".to_string())]
        );
        let title = db.chats().get(&one).unwrap().unwrap().title;
        assert_eq!(title.as_deref(), Some("Which leads posted?"));
    }

    #[test]
    fn answers_a_chat_left_waiting_when_the_app_quit() {
        let db = Database::open_in_memory().unwrap();
        let one = db.chats().start().unwrap().id;
        let two = db.chats().start().unwrap().id;
        db.messages()
            .add(&one, Role::User, "Which leads posted?")
            .unwrap();
        db.messages()
            .add(&one, Role::Claude, "Mohamed did.")
            .unwrap();
        assert_eq!(db.messages().answer_interrupted().unwrap(), 0);

        db.messages()
            .add(&one, Role::User, "And yesterday?")
            .unwrap();
        db.messages()
            .add(&two, Role::User, "Tidy my notes")
            .unwrap();

        assert_eq!(db.messages().answer_interrupted().unwrap(), 2);
        for chat in [&one, &two] {
            let last = texts(&db, chat).pop().unwrap();
            assert_eq!(last, (Role::Error, INTERRUPTED.to_string()));
        }
        assert_eq!(db.messages().answer_interrupted().unwrap(), 0);
    }

    #[test]
    fn deleting_a_chat_deletes_its_messages() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        db.messages().add(&chat, Role::User, "Hi").unwrap();

        db.chats().delete(&chat).unwrap();

        assert!(db.messages().for_chat(&chat).unwrap().is_empty());
    }
}
