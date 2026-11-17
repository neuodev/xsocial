//! Each member's chats with the Xsocial agent, their messages, and the images sent with them
//! (their bytes in R2, src/chats.rs). See migrations/0013_chats.sql.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::messages::{Attachment, Compacted, Role, ToolStatus, title};

use super::{Db, changes, ms, optional};

pub struct Chats<'a> {
    pub(super) db: &'a Db,
}

/// A chat, as the desktop's `Chat` (desktop/src-tauri/src/models/chats.rs).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub title: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A chat's Claude Code session, and the desktop it is on.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub device: String,
}

/// What a reader of a chat already has, to read only what changed since ([`Chats::messages_since`]).
pub struct Since<'a> {
    /// The id of the last message it has; `None` for none, which reads them all.
    pub after: Option<&'a str>,
    /// The messages it has that may have changed since: its tool calls still running.
    pub refresh: &'a [String],
}

/// A message, as the desktop's `Message` (desktop/src-tauri/src/models/messages.rs).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    pub text: String,
    pub tool_input: Option<Value>,
    pub tool_status: Option<ToolStatus>,
    pub tool_output: Option<String>,
    pub proposal_id: Option<String>,
    pub images: Vec<Attached>,
    /// The files the member sent with it, in order, without their bytes; none for most.
    pub files: Vec<SentFile>,
    pub page: Option<PageRef>,
    /// What it is about, as each stood then: on a member's message, what they attached as
    /// context; on a tool call, what the tool made or read (a post drafted). None for most.
    pub attachments: Vec<Attachment>,
    /// For a compaction, the tokens the chat held before it and its summary after (0032).
    pub compacted: Option<Compacted>,
    pub created_at: i64,
}

/// An image as its message lists it, without its bytes.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub id: String,
    pub media_type: String,
}

/// A file as its message lists it, without its bytes: `{ "id": "…", "name": "Q3 deck.pdf",
/// "mediaType": "application/pdf", "bytes": 482113 }`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentFile {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub bytes: i64,
}

/// The page a message carried.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PageRef {
    pub title: String,
    pub url: String,
}

/// A message about to be added.
pub struct NewMessage<'a> {
    pub id: &'a str,
    pub chat: &'a str,
    pub role: Role,
    /// Trimmed, not blank: the caller checks.
    pub text: &'a str,
    pub proposal: Option<&'a str>,
    pub page: Option<&'a PageRef>,
    /// For a tool: what the agent gave it.
    pub tool_input: Option<&'a Value>,
    /// What a member's message is about, as each stood when sent.
    pub attachments: &'a [Attachment],
    /// For a compaction: the tokens before and after; for nothing else.
    pub compacted: Option<Compacted>,
}

/// A message as read, its JSON and its images as text.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    chat_id: String,
    role: Role,
    text: String,
    tool_input: Option<String>,
    tool_status: Option<ToolStatus>,
    tool_output: Option<String>,
    proposal_id: Option<String>,
    page_title: Option<String>,
    page_url: Option<String>,
    attachments: String,
    images: String,
    files: String,
    tokens_before: Option<u32>,
    tokens_after: Option<u32>,
    created_at: i64,
}

impl Row {
    fn message(self) -> worker::Result<Message> {
        let unreadable = |error: serde_json::Error| worker::Error::RustError(error.to_string());
        let tool_input = self
            .tool_input
            .map(|input| serde_json::from_str(&input))
            .transpose()
            .map_err(unreadable)?;
        let page = self
            .page_title
            .zip(self.page_url)
            .map(|(title, url)| PageRef { title, url });
        Ok(Message {
            id: self.id,
            chat_id: self.chat_id,
            role: self.role,
            text: self.text,
            tool_input,
            tool_status: self.tool_status,
            tool_output: self.tool_output,
            proposal_id: self.proposal_id,
            images: serde_json::from_str(&self.images).map_err(unreadable)?,
            files: serde_json::from_str(&self.files).map_err(unreadable)?,
            page,
            // The snapshots kept as a JSON array (0028).
            attachments: serde_json::from_str(&self.attachments).map_err(unreadable)?,
            // Both kept for a compaction alone (0032's CHECKs), so both or neither.
            compacted: self
                .tokens_before
                .zip(self.tokens_after)
                .map(|(before, after)| Compacted { before, after }),
            created_at: self.created_at,
        })
    }
}

const CHAT: &str = "id, title, created_at AS createdAt, updated_at AS updatedAt";

/// The columns of a message, with its images and its files each as a JSON array in order.
const MESSAGE: &str = "messages.id, messages.chat_id AS chatId, messages.role, messages.text,
    messages.tool_input AS toolInput, messages.tool_status AS toolStatus,
    messages.tool_output AS toolOutput, messages.proposal_id AS proposalId,
    messages.page_title AS pageTitle, messages.page_url AS pageUrl,
    messages.attachments, messages.tokens_before AS tokensBefore,
    messages.tokens_after AS tokensAfter,
    (SELECT json_group_array(json_object('id', id, 'mediaType', media_type) ORDER BY position)
     FROM message_images WHERE message_images.message_id = messages.id) AS images,
    (SELECT json_group_array(json_object('id', id, 'name', name, 'mediaType', media_type,
                                         'bytes', bytes) ORDER BY position)
     FROM message_files WHERE message_files.message_id = messages.id) AS files,
    messages.created_at AS createdAt";

impl Chats<'_> {
    /// `member`'s chats in `org`, the latest written in first.
    pub async fn of_member(&self, org: &str, member: &str) -> worker::Result<Vec<Chat>> {
        self.db
            .statement(
                &format!(
                    "SELECT {CHAT} FROM chats WHERE org_id = ?1 AND member_id = ?2
                     ORDER BY updated_at DESC, id"
                ),
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .all()
            .await?
            .results()
    }

    /// `member`'s chat `id` in `org`; `None` for another's, or none.
    pub async fn get(&self, org: &str, member: &str, id: &str) -> worker::Result<Option<Chat>> {
        self.db
            .statement(
                &format!(
                    "SELECT {CHAT} FROM chats WHERE org_id = ?1 AND member_id = ?2 AND id = ?3"
                ),
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Starts an empty chat `id` for `member` at `now`.
    pub async fn start(&self, org: &str, member: &str, id: &str, now: i64) -> worker::Result<Chat> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO chats (id, org_id, member_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4) RETURNING {CHAT}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    ms(now),
                ],
            )?
            .first(None)
            .await?
            .ok_or_else(|| worker::Error::RustError("starting a chat returned no row".into()))
    }

    /// Deletes `member`'s chat `id`, with its messages; whether there was one.
    pub async fn delete(&self, org: &str, member: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM chats WHERE org_id = ?1 AND member_id = ?2 AND id = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// The chat `id`'s Claude Code session, and its desktop; `None` before the agent answered.
    pub async fn session(&self, org: &str, id: &str) -> worker::Result<Option<Session>> {
        self.db
            .statement(
                "SELECT session_id AS id, session_device AS device FROM chats
                 WHERE org_id = ?1 AND id = ?2 AND session_id IS NOT NULL",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Keeps `session`, on `device`, as the chat `id`'s.
    pub async fn set_session(&self, org: &str, id: &str, session: &Session) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE chats SET session_id = ?3, session_device = ?4 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&session.id),
                    D1Type::Text(&session.device),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// The chat `chat`'s messages, in order.
    pub async fn messages(&self, org: &str, chat: &str) -> worker::Result<Vec<Message>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {MESSAGE} FROM messages WHERE org_id = ?1 AND chat_id = ?2
                     ORDER BY created_at, rowid"
                ),
                &[D1Type::Text(org), D1Type::Text(chat)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::message).collect()
    }

    /// What changed in the chat `chat` since a reader last read it (`since`): the messages after
    /// the last it has, in order, and those it names to read again as they stand now (its tool
    /// calls still running when it read them, which a tool's end changes in place).
    ///
    /// | messages      | after | refresh | answer      |
    /// | ------------- | ----- | ------- | ----------- |
    /// | m1, t2, m3    | m1    | []      | t2, m3      |
    /// | m1, t2 (done) | t2    | [t2]    | t2          |
    /// | m1, t2, m3    | none  | []      | m1, t2, m3  |
    pub async fn messages_since(
        &self,
        org: &str,
        chat: &str,
        since: &Since<'_>,
    ) -> worker::Result<Vec<Message>> {
        let refresh = serde_json::to_string(since.refresh)
            .map_err(|error| worker::Error::RustError(format!("the ids to read: {error}")))?;
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {MESSAGE} FROM messages
                     WHERE org_id = ?1 AND chat_id = ?2
                       AND (?3 IS NULL
                            OR (created_at, rowid) > (SELECT created_at, rowid FROM messages AS last
                                                      WHERE last.org_id = ?1 AND last.id = ?3)
                            OR messages.id IN (SELECT value FROM json_each(?4)))
                     ORDER BY created_at, rowid"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(chat),
                    optional(since.after),
                    D1Type::Text(&refresh),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::message).collect()
    }

    /// One message of the org's; `None` for none.
    pub async fn message(&self, org: &str, id: &str) -> worker::Result<Option<Message>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {MESSAGE} FROM messages WHERE org_id = ?1 AND messages.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::message).transpose()
    }

    /// Adds `new` to its chat at `now`, for the caller's batch: a tool call running, or a
    /// message, which moves the chat to the top of the list.
    pub fn add_message(
        &self,
        org: &str,
        new: &NewMessage<'_>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let input = new.tool_input.map(Value::to_string);
        let status = (new.role == Role::Tool).then_some(ToolStatus::Running.as_str());
        let attachments = json_of(new.attachments)?;
        // A compaction's token counts, as D1 takes integers (i32: up to 2,147,483,647, far past
        // any context window); null for any other message.
        let tokens = |count: Option<u32>| {
            count.map_or(D1Type::Null, |count| {
                D1Type::Integer(i32::try_from(count).unwrap_or(i32::MAX))
            })
        };
        self.db.statement(
            "INSERT INTO messages (id, org_id, chat_id, role, text, tool_input, tool_status,
                                   proposal_id, page_title, page_url, attachments, created_at,
                                   tokens_before, tokens_after)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            &[
                D1Type::Text(new.id),
                D1Type::Text(org),
                D1Type::Text(new.chat),
                D1Type::Text(new.role.as_str()),
                D1Type::Text(new.text),
                optional(input.as_deref()),
                optional(status),
                optional(new.proposal),
                optional(new.page.map(|page| page.title.as_str())),
                optional(new.page.map(|page| page.url.as_str())),
                D1Type::Text(&attachments),
                ms(now),
                tokens(new.compacted.map(|compacted| compacted.before)),
                tokens(new.compacted.map(|compacted| compacted.after)),
            ],
        )
    }

    /// Moves the chat `chat` up the list at `now`, titled by `text` when it has no title yet: a
    /// member's first message names it. For the caller's batch.
    pub fn touch(
        &self,
        org: &str,
        chat: &str,
        text: Option<&str>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let titled = text.map(title);
        self.db.statement(
            "UPDATE chats SET updated_at = ?3, title = coalesce(title, ?4)
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(chat),
                ms(now),
                optional(titled.as_deref()),
            ],
        )
    }

    /// Records the image `id` at `position` of the message `message`, for the caller's batch.
    pub fn add_image(
        &self,
        org: &str,
        message: &str,
        id: &str,
        position: usize,
        media_type: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO message_images (id, org_id, message_id, position, media_type)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            &[
                D1Type::Text(id),
                D1Type::Text(org),
                D1Type::Text(message),
                D1Type::Integer(i32::try_from(position).unwrap_or(i32::MAX)),
                D1Type::Text(media_type),
            ],
        )
    }

    /// Records the file `file` at `position` of the message `message`, for the caller's batch.
    pub fn add_file(
        &self,
        org: &str,
        message: &str,
        position: usize,
        file: &SentFile,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO message_files (id, org_id, message_id, position, name, media_type, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            &[
                D1Type::Text(&file.id),
                D1Type::Text(org),
                D1Type::Text(message),
                D1Type::Integer(i32::try_from(position).unwrap_or(i32::MAX)),
                D1Type::Text(&file.name),
                D1Type::Text(&file.media_type),
                D1Type::Integer(i32::try_from(file.bytes).unwrap_or(i32::MAX)),
            ],
        )
    }

    /// The file `id` as its message lists it, of a message in a chat of `member`'s; `None` for
    /// another's, or none.
    pub async fn file(
        &self,
        org: &str,
        member: &str,
        id: &str,
    ) -> worker::Result<Option<SentFile>> {
        self.db
            .statement(
                "SELECT message_files.id, message_files.name, message_files.media_type AS mediaType,
                        message_files.bytes
                 FROM message_files
                 JOIN messages ON messages.id = message_files.message_id
                 JOIN chats ON chats.id = messages.chat_id
                 WHERE message_files.org_id = ?1 AND chats.member_id = ?2
                   AND message_files.id = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Ends the tool call `id`, of a chat of `member`'s: `status`, what it returned, the proposal
    /// it was about, and what it made or read, as snapshots. False for none such still running.
    pub async fn finish_tool(
        &self,
        org: &str,
        member: &str,
        id: &str,
        finished: &Finished<'_>,
    ) -> worker::Result<bool> {
        let attachments = json_of(finished.attachments)?;
        let result = self
            .db
            .statement(
                "UPDATE messages SET tool_status = ?4, tool_output = ?5,
                                     proposal_id = coalesce(?6, proposal_id), attachments = ?7
                 WHERE org_id = ?1 AND id = ?3 AND role = 'tool' AND tool_status = 'running'
                   AND chat_id IN (SELECT id FROM chats WHERE org_id = ?1 AND member_id = ?2)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(id),
                    D1Type::Text(finished.status.as_str()),
                    D1Type::Text(finished.output),
                    optional(finished.proposal),
                    D1Type::Text(&attachments),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// The image `id`'s type, of a message in a chat of `member`'s; `None` for another's.
    pub async fn image(&self, org: &str, member: &str, id: &str) -> worker::Result<Option<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Typed {
            media_type: String,
        }
        let typed: Option<Typed> = self
            .db
            .statement(
                "SELECT message_images.media_type AS mediaType FROM message_images
                 JOIN messages ON messages.id = message_images.message_id
                 JOIN chats ON chats.id = messages.chat_id
                 WHERE message_images.org_id = ?1 AND chats.member_id = ?2
                   AND message_images.id = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(typed.map(|typed| typed.media_type))
    }
}

/// How a tool call ended.
pub struct Finished<'a> {
    pub status: ToolStatus,
    pub output: &'a str,
    pub proposal: Option<&'a str>,
    /// What the tool made or read, as each stood then (a post drafted); none for most.
    pub attachments: &'a [Attachment],
}

/// Snapshots as the JSON array the column keeps: `[]` for none.
fn json_of(attachments: &[Attachment]) -> worker::Result<String> {
    serde_json::to_string(attachments).map_err(|error| worker::Error::RustError(error.to_string()))
}
