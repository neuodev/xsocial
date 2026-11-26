//! The messages written in the org's conversations (`conversation_messages`, docs/chat.md §3):
//! each conversation's, newest first, and each thread's replies, oldest first, every read
//! answering core's `Message`. A thread's root keeps its line ("3 replies"), recounted from its
//! replies as each lands or goes ([`Messages::recount_thread`]).

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::conversations::message::{
    MAX_REPLIERS, Message, MessageFile, MessagePage, Reaction, Replies,
};
use xsocial_core::ids::{ConversationId, MessageId, OrgId, UserId};

use super::conversation::OrgConversation;
use crate::models::{Db, ms};

pub struct Messages<'a> {
    pub(in crate::models) db: &'a Db,
}

/// The columns a message is read with, from the table aliased `m`, with its reactions (each emoji
/// once, in the order first given, its members in the order they gave it) and its files (in the
/// order attached), each gathered as JSON text.
const MESSAGE_COLUMNS: &str = "m.id, m.conversation_id AS conversation, m.author_id AS author,
    m.thread_id AS thread, m.text, m.also_in_conversation AS alsoInConversation,
    m.reply_count AS replyCount, m.replied_at AS repliedAt, m.repliers,
    m.created_at AS createdAt, m.edited_at AS editedAt, m.deleted_at AS deletedAt,
    (SELECT json_group_array(json_object('emoji', emoji, 'members', json(members))) FROM (
        SELECT emoji, json_group_array(member_id) AS members, min(created_at) AS first_given
        FROM (SELECT * FROM conversation_reactions AS r WHERE r.message_id = m.id
              ORDER BY r.created_at, r.member_id)
        GROUP BY emoji ORDER BY first_given, emoji
    )) AS reactions,
    (SELECT json_group_array(json_object('id', f.id, 'name', f.name,
                                         'mediaType', f.media_type, 'size', f.size)) FROM (
        SELECT * FROM conversation_files AS f WHERE f.message_id = m.id
        ORDER BY f.created_at, f.id
    ) AS f) AS files";

/// A message in its org: which one a query is about.
pub struct OrgMessage<'a> {
    pub org: &'a OrgId,
    pub id: &'a MessageId,
}

/// A message to write: in `conversation`, a reply when `thread` names its root.
pub struct NewMessage<'a> {
    pub conversation: &'a OrgConversation<'a>,
    pub id: &'a MessageId,
    pub author: &'a UserId,
    pub thread: Option<&'a MessageId>,
    /// Markdown, trimmed.
    pub text: &'a str,
    pub also_in_conversation: bool,
}

/// Which page of messages to read: from the message `from` on (the previous page's `next`; the
/// first page when `None`), `limit` at most.
pub struct MessagePageAsked<'a> {
    pub from: Option<&'a MessageId>,
    pub limit: usize,
}

/// A message as a row reads, before its flags and its thread's line become core's `Message`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageRow {
    id: MessageId,
    conversation: ConversationId,
    author: UserId,
    thread: Option<MessageId>,
    text: String,
    /// 1 or 0: D1 answers SQLite's integers as numbers, never as booleans.
    also_in_conversation: i64,
    reply_count: i64,
    replied_at: Option<i64>,
    /// The first repliers' ids as JSON text: `["u2","u3"]`.
    repliers: String,
    created_at: i64,
    edited_at: Option<i64>,
    deleted_at: Option<i64>,
    /// Its reactions as JSON text: `[{"emoji":"👍","members":["u2"]}]`.
    reactions: String,
    /// Its files as JSON text: `[{"id":"f1","name":"plan.pdf","mediaType":"…","size":52011}]`.
    files: String,
}

/// Parses the JSON text a row gathered into `T`; an error naming `what` for a text the query
/// never makes.
fn parse_gathered<T: serde::de::DeserializeOwned>(
    json_text: &str,
    what: &str,
) -> worker::Result<T> {
    serde_json::from_str(json_text)
        .map_err(|error| worker::Error::RustError(format!("a message's {what}: {error}")))
}

impl MessageRow {
    /// Turns the row into core's `Message`: its thread's line only on a root with replies, its
    /// repliers, reactions and files read from their JSON text; an error for a text the table
    /// never holds.
    fn parse_message(self) -> worker::Result<Message> {
        let repliers: Vec<UserId> = parse_gathered(&self.repliers, "repliers")?;
        let reactions: Vec<Reaction> = parse_gathered(&self.reactions, "reactions")?;
        let files: Vec<MessageFile> = parse_gathered(&self.files, "files")?;
        let replies = match (self.reply_count, self.replied_at) {
            (count, Some(last_at)) if count > 0 => Some(Replies {
                count: u32::try_from(count).unwrap_or(u32::MAX),
                last_at,
                repliers,
            }),
            _ => None,
        };
        Ok(Message {
            id: self.id,
            conversation: self.conversation,
            author: self.author,
            thread: self.thread,
            text: self.text,
            also_in_conversation: self.also_in_conversation != 0,
            created_at: self.created_at,
            edited_at: self.edited_at,
            deleted_at: self.deleted_at,
            replies,
            reactions,
            files,
        })
    }
}

/// Parses every row read into core's `Message`, in their order.
fn parse_messages(rows: Vec<MessageRow>) -> worker::Result<Vec<Message>> {
    rows.into_iter().map(MessageRow::parse_message).collect()
}

/// Binds an id that may be missing: its text, or SQL's null.
fn bind_optional_id(id: Option<&MessageId>) -> D1Type<'_> {
    id.map_or(D1Type::Null, |id| D1Type::Text(id.as_str()))
}

impl Messages<'_> {
    /// Writes `message` at `now`, for a batch: a reply's root recounted after it
    /// ([`Messages::recount_thread`]).
    pub fn add_message(
        &self,
        message: &NewMessage<'_>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO conversation_messages (id, org_id, conversation_id, author_id, thread_id,
                 text, also_in_conversation, reply_count, replied_at, repliers, created_at,
                 edited_at, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, NULL, '[]', ?8, NULL, NULL)",
            &[
                D1Type::Text(message.id.as_str()),
                D1Type::Text(message.conversation.org.as_str()),
                D1Type::Text(message.conversation.id.as_str()),
                D1Type::Text(message.author.as_str()),
                bind_optional_id(message.thread),
                D1Type::Text(message.text),
                D1Type::Integer(i32::from(message.also_in_conversation)),
                ms(now),
            ],
        )
    }

    /// Counts the thread of the root `root` again from its replies, for a batch after one lands
    /// or goes: how many, when the last was written, and its first repliers, in the order they
    /// first replied, at most [`MAX_REPLIERS`].
    pub fn recount_thread(&self, root: &OrgMessage<'_>) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE conversation_messages SET
                 reply_count = (SELECT count(*) FROM conversation_messages AS r
                                WHERE r.thread_id = conversation_messages.id),
                 replied_at = (SELECT max(r.created_at) FROM conversation_messages AS r
                               WHERE r.thread_id = conversation_messages.id),
                 repliers = (SELECT json_group_array(author_id) FROM (
                     SELECT r.author_id FROM conversation_messages AS r
                     WHERE r.thread_id = conversation_messages.id
                     GROUP BY r.author_id ORDER BY min(r.created_at) LIMIT ?3))
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(root.org.as_str()),
                D1Type::Text(root.id.as_str()),
                D1Type::Integer(i32::try_from(MAX_REPLIERS).unwrap_or(i32::MAX)),
            ],
        )
    }

    /// Reads the message `message`; `None` when its org has none of that id.
    pub async fn read_message(&self, message: &OrgMessage<'_>) -> worker::Result<Option<Message>> {
        let row: Option<MessageRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM conversation_messages AS m
                     WHERE m.org_id = ?1 AND m.id = ?2"
                ),
                &[
                    D1Type::Text(message.org.as_str()),
                    D1Type::Text(message.id.as_str()),
                ],
            )?
            .first(None)
            .await?;
        row.map(MessageRow::parse_message).transpose()
    }

    /// Replaces the text of `message` with `text` (trimmed) at `now`.
    pub async fn edit_message(
        &self,
        message: &OrgMessage<'_>,
        text: &str,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE conversation_messages SET text = ?3, edited_at = ?4
                 WHERE org_id = ?1 AND id = ?2 AND deleted_at IS NULL",
                &[
                    D1Type::Text(message.org.as_str()),
                    D1Type::Text(message.id.as_str()),
                    D1Type::Text(text),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Deletes `message` at `now`, for a batch, in two statements: a root with replies keeps its
    /// row, its text emptied and marked deleted; any other message goes.
    pub fn delete_message(
        &self,
        message: &OrgMessage<'_>,
        now: i64,
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let emptied = self.db.statement(
            "UPDATE conversation_messages SET text = '', deleted_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND reply_count > 0",
            &[
                D1Type::Text(message.org.as_str()),
                D1Type::Text(message.id.as_str()),
                ms(now),
            ],
        )?;
        let deleted = self.db.statement(
            "DELETE FROM conversation_messages WHERE org_id = ?1 AND id = ?2 AND reply_count = 0",
            &[
                D1Type::Text(message.org.as_str()),
                D1Type::Text(message.id.as_str()),
            ],
        )?;
        Ok([emptied, deleted])
    }

    /// Deletes the root `root` once it is marked deleted and has no reply left, for a batch after
    /// its last reply is deleted and it is recounted: nothing is left to show of it.
    pub fn delete_emptied_root(
        &self,
        root: &OrgMessage<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM conversation_messages
             WHERE org_id = ?1 AND id = ?2 AND deleted_at IS NOT NULL AND reply_count = 0",
            &[
                D1Type::Text(root.org.as_str()),
                D1Type::Text(root.id.as_str()),
            ],
        )
    }

    /// Lists one page of `conversation`'s messages, the newest first: its roots, and the replies
    /// sent to it too. A `from` that isn't one of its messages gives an empty page.
    pub async fn list_conversation_messages(
        &self,
        conversation: &OrgConversation<'_>,
        asked: &MessagePageAsked<'_>,
    ) -> worker::Result<MessagePage> {
        // ?1 the org, ?2 the conversation, ?3 the cursor, ?4 one more than asked, to know
        // whether a next page starts after it.
        let rows: Vec<MessageRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM conversation_messages AS m
                     WHERE m.org_id = ?1 AND m.conversation_id = ?2
                       AND (m.thread_id IS NULL OR m.also_in_conversation = 1)
                       AND (?3 IS NULL OR (m.created_at, m.id) <= (
                           SELECT f.created_at, f.id FROM conversation_messages AS f
                           WHERE f.org_id = ?1 AND f.conversation_id = ?2 AND f.id = ?3))
                     ORDER BY m.created_at DESC, m.id DESC LIMIT ?4"
                ),
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    bind_optional_id(asked.from),
                    D1Type::Integer(i32::try_from(asked.limit + 1).unwrap_or(i32::MAX)),
                ],
            )?
            .all()
            .await?
            .results()?;
        let mut messages = parse_messages(rows)?;
        // One read past the page's end: its id starts the next page.
        let next = (messages.len() > asked.limit)
            .then(|| messages.pop().map(|message| message.id))
            .flatten();
        Ok(MessagePage { messages, next })
    }

    /// Lists one page of the replies in the thread of `root`, the oldest first, and the id of the
    /// next page's first reply. A `from` that isn't one of its replies gives an empty page.
    pub async fn list_thread_replies(
        &self,
        root: &OrgMessage<'_>,
        asked: &MessagePageAsked<'_>,
    ) -> worker::Result<(Vec<Message>, Option<MessageId>)> {
        // ?1 the org, ?2 the root, ?3 the cursor, ?4 one more than asked.
        let rows: Vec<MessageRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM conversation_messages AS m
                     WHERE m.org_id = ?1 AND m.thread_id = ?2
                       AND (?3 IS NULL OR (m.created_at, m.id) >= (
                           SELECT f.created_at, f.id FROM conversation_messages AS f
                           WHERE f.org_id = ?1 AND f.thread_id = ?2 AND f.id = ?3))
                     ORDER BY m.created_at, m.id LIMIT ?4"
                ),
                &[
                    D1Type::Text(root.org.as_str()),
                    D1Type::Text(root.id.as_str()),
                    bind_optional_id(asked.from),
                    D1Type::Integer(i32::try_from(asked.limit + 1).unwrap_or(i32::MAX)),
                ],
            )?
            .all()
            .await?
            .results()?;
        let mut replies = parse_messages(rows)?;
        let next = (replies.len() > asked.limit)
            .then(|| replies.pop().map(|reply| reply.id))
            .flatten();
        Ok((replies, next))
    }
}
