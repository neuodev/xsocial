//! The messages of a chat with the Xsocial agent (`models::chats`): what the user wrote, what the
//! agent answered, why it could not answer when it could not, and every tool it called while
//! answering, as it happened. A message can carry a proposal, which the chat shows as its card.

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::db::{Database, new_id, now};
use crate::models::images::Attached;
use crate::models::text_enum;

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

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    /// What was said; for a tool, its name, e.g. "list_proposals".
    pub text: String,
    /// What the agent gave the tool; only for a tool.
    pub tool_input: Option<Value>,
    /// Where the tool call stands; only for a tool.
    pub tool_status: Option<ToolStatus>,
    /// What the tool returned, as text: its JSON, or why it failed. Only for a tool once it
    /// returned, and not for one recorded before this was kept.
    pub tool_output: Option<String>,
    /// The proposal it carries, shown as its card: the one the user asked to revise, or the one
    /// a tool read or rewrote.
    pub proposal_id: Option<String>,
    /// The images the user sent with it, in order (`models::images`); none for any other.
    pub images: Vec<Attached>,
    /// The page open in Chrome the user sent with it (@page in the extension's panel); `None`
    /// for any other.
    pub page: Option<PageRef>,
    pub created_at: i64,
}

/// Which page a message carried, as the chat names it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageRef {
    /// "Jane Doe | LinkedIn".
    pub title: String,
    /// "https://www.linkedin.com/in/jane-doe/".
    pub url: String,
}

/// The columns of a message, with its images as a JSON array in order (`[{"id": "…",
/// "mediaType": "image/png"}]`, `[]` for none), which [`Message::from_row`] reads.
const SELECT_MESSAGE: &str = "
    SELECT messages.*,
        (SELECT json_group_array(
                    json_object('id', id, 'mediaType', media_type) ORDER BY position)
         FROM message_images WHERE message_images.message_id = messages.id) AS images
    FROM messages";

impl Message {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let tool_input: Option<String> = row.get("tool_input")?;
        // The column's CHECK keeps it valid JSON.
        let tool_input = tool_input
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(unreadable)?;
        let images: String = row.get("images")?;
        let images = serde_json::from_str(&images).map_err(unreadable)?;
        // The table's CHECK sets both or neither.
        let title: Option<String> = row.get("page_title")?;
        let url: Option<String> = row.get("page_url")?;
        let page = title.zip(url).map(|(title, url)| PageRef { title, url });
        Ok(Self {
            id: row.get("id")?,
            chat_id: row.get("chat_id")?,
            role: row.get("role")?,
            text: row.get("text")?,
            tool_input,
            tool_status: row.get("tool_status")?,
            tool_output: row.get("tool_output")?,
            proposal_id: row.get("proposal_id")?,
            images,
            page,
            created_at: row.get("created_at")?,
        })
    }
}

// A column holding JSON that does not read as it should: the read fails, rather than showing the
// message without it.
fn unreadable(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

/// How a tool call ended, as [`Messages::finish_tool`] records it.
pub struct Finished<'a> {
    pub status: ToolStatus,
    /// What the tool returned, as text: its JSON, or why it failed.
    pub output: &'a str,
    /// The proposal it read or rewrote, if any.
    pub proposal_id: Option<&'a str>,
}

/// What tells the user Claude's answer was lost, when the app closed while Claude was answering.
pub const INTERRUPTED: &str = "Xsocial closed before it answered. Send your message again.";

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
        self.add_with(chat_id, role, text, None)
    }

    /// Adds a message carrying a proposal, e.g. the user's "revise this", with the proposal they
    /// asked about. As [`Self::add`] otherwise.
    pub fn add_with(
        &self,
        chat_id: &str,
        role: Role,
        text: &str,
        proposal_id: Option<&str>,
    ) -> rusqlite::Result<Option<Message>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let message = self.db.connection().query_row(
            // A new message has no images yet (Images::add).
            "INSERT INTO messages (id, chat_id, role, text, proposal_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING *, '[]' AS images",
            params![new_id(), chat_id, role, text, proposal_id, now()],
            Message::from_row,
        )?;
        self.db.chats().touch(chat_id, text)?;
        Ok(Some(message))
    }

    /// Records which page a message carried, for the chat to name it.
    pub fn refer(&self, id: &str, page: &PageRef) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE messages SET page_title = ?2, page_url = ?3 WHERE id = ?1",
            params![id, page.title, page.url],
        )?;
        Ok(())
    }

    /// Records that the agent started calling a tool, e.g. "list_proposals" with its input.
    /// Its status is `running` until [`Self::finish_tool`].
    pub fn start_tool(
        &self,
        chat_id: &str,
        name: &str,
        input: &Value,
    ) -> rusqlite::Result<Message> {
        self.db.connection().query_row(
            "INSERT INTO messages (id, chat_id, role, text, tool_input, tool_status, created_at)
             VALUES (?1, ?2, 'tool', ?3, ?4, 'running', ?5) RETURNING *, '[]' AS images",
            params![new_id(), chat_id, name, input.to_string(), now()],
            Message::from_row,
        )
    }

    /// Records how a tool call ended: its status, what it returned (`output`), and the proposal
    /// it read or rewrote, if any, for the chat to show as its card.
    pub fn finish_tool(&self, id: &str, finished: Finished) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE messages
             SET tool_status = ?2, tool_output = ?3, proposal_id = coalesce(?4, proposal_id)
             WHERE id = ?1 AND role = 'tool'",
            params![id, finished.status, finished.output, finished.proposal_id],
        )?;
        Ok(())
    }

    /// A chat's messages, oldest first.
    pub fn for_chat(&self, chat_id: &str) -> rusqlite::Result<Vec<Message>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_MESSAGE} WHERE chat_id = ?1 ORDER BY created_at, messages.rowid"
        ))?;
        let rows = statement.query_map([chat_id], Message::from_row)?;
        rows.collect()
    }

    /// Answers, with [`INTERRUPTED`], every chat the agent was still answering: its last message
    /// is the user's, or a tool call. Called at launch: the app quit while the agent worked, and
    /// its answer is lost; a tool left running is marked failed. Returns how many it answered.
    ///
    /// For example, a chat ending "user: which leads posted?", or with a tool still running,
    /// gets an error message after it; one ending with the agent's answer is left as it is.
    pub fn answer_interrupted(&self) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE messages SET tool_status = 'failed' WHERE tool_status = 'running'",
            [],
        )?;
        let waiting: Vec<String> = {
            let connection = self.db.connection();
            let mut statement = connection.prepare(
                "SELECT last.chat_id FROM messages AS last
                 WHERE last.role IN ('user', 'tool')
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
    fn records_a_tool_call_from_start_to_end() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        db.messages()
            .add(&chat, Role::User, "Which leads?")
            .unwrap();

        let input = serde_json::json!({ "status": "proposed" });
        let call = db
            .messages()
            .start_tool(&chat, "list_proposals", &input)
            .unwrap();
        assert_eq!(call.tool_status, Some(ToolStatus::Running));
        assert_eq!(call.tool_input, Some(input));
        assert_eq!(call.tool_output, None);
        db.messages()
            .finish_tool(
                &call.id,
                Finished {
                    status: ToolStatus::Done,
                    output: r#"{"proposals":[]}"#,
                    proposal_id: None,
                },
            )
            .unwrap();

        let done = db.messages().for_chat(&chat).unwrap().pop().unwrap();
        assert_eq!(
            (done.role, done.text.as_str()),
            (Role::Tool, "list_proposals")
        );
        assert_eq!(done.tool_status, Some(ToolStatus::Done));
        assert_eq!(done.tool_output.as_deref(), Some(r#"{"proposals":[]}"#));
        assert_eq!(done.proposal_id, None);
    }

    #[test]
    fn fails_a_tool_left_running_when_the_app_quit() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        db.messages()
            .add(&chat, Role::User, "Which leads?")
            .unwrap();
        db.messages()
            .start_tool(&chat, "list_leads", &serde_json::json!({}))
            .unwrap();

        assert_eq!(db.messages().answer_interrupted().unwrap(), 1);

        let messages = db.messages().for_chat(&chat).unwrap();
        let statuses: Vec<(Role, Option<ToolStatus>)> = messages
            .iter()
            .map(|message| (message.role, message.tool_status))
            .collect();
        assert_eq!(
            statuses,
            [
                (Role::User, None),
                (Role::Tool, Some(ToolStatus::Failed)),
                (Role::Error, None)
            ]
        );
    }

    #[test]
    fn names_the_page_a_message_carried() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        let plain = db.messages().add(&chat, Role::User, "Hi").unwrap().unwrap();
        let about = db
            .messages()
            .add(&chat, Role::User, "Who is this?")
            .unwrap()
            .unwrap();
        let page = PageRef {
            title: "Jane Doe | LinkedIn".to_string(),
            url: "https://www.linkedin.com/in/jane-doe/".to_string(),
        };

        db.messages().refer(&about.id, &page).unwrap();

        let pages: Vec<Option<PageRef>> = db
            .messages()
            .for_chat(&chat)
            .unwrap()
            .into_iter()
            .map(|message| message.page)
            .collect();
        assert_eq!(pages, [None, Some(page)]);
        assert_eq!(plain.page, None);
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
