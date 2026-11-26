//! The files sent in the org's conversations (`conversation_files`, docs/chat.md §3), their bytes
//! in R2: each uploaded first, with no message, then attached to the message its uploader
//! writes with it. A message reads its files with it (messages.rs).

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{ConversationId, MessageFileId, MessageId, OrgId, UserId};

use super::conversation::OrgConversation;
use crate::models::{Db, json, ms};

pub struct ConversationFiles<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A file uploaded, before any message has it.
pub struct NewConversationFile<'a> {
    pub conversation: &'a OrgConversation<'a>,
    pub id: &'a MessageFileId,
    pub uploader: &'a UserId,
    /// Its name as sent, trimmed: "plan.pdf".
    pub name: &'a str,
    pub media_type: &'a str,
    /// Its size in bytes.
    pub size: usize,
}

/// The files `uploader` attaches to `message`, in `conversation`.
pub struct FilesToAttach<'a> {
    pub conversation: &'a OrgConversation<'a>,
    pub message: &'a MessageId,
    pub uploader: &'a UserId,
    pub files: &'a [MessageFileId],
}

/// A file as stored: what it is, and where it was sent.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    pub id: MessageFileId,
    pub conversation: ConversationId,
    /// The message it is attached to; `None` until its uploader sends it.
    pub message: Option<MessageId>,
    pub uploaded_by: UserId,
    pub name: String,
    pub media_type: String,
}

/// A count, as `SELECT count(*) AS count` reads.
#[derive(Deserialize)]
struct CountRow {
    count: usize,
}

impl ConversationFiles<'_> {
    /// Keeps the file `file`, uploaded at `now`, with no message yet.
    pub async fn add_file(&self, file: &NewConversationFile<'_>, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO conversation_files (id, org_id, conversation_id, message_id,
                                                 uploaded_by, name, media_type, size, created_at)
                 VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8)",
                &[
                    D1Type::Text(file.id.as_str()),
                    D1Type::Text(file.conversation.org.as_str()),
                    D1Type::Text(file.conversation.id.as_str()),
                    D1Type::Text(file.uploader.as_str()),
                    D1Type::Text(file.name),
                    D1Type::Text(file.media_type),
                    D1Type::Real(file.size as f64),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Counts those of `attachment.files` its uploader may attach: theirs, uploaded in its
    /// conversation, and attached to no message yet.
    pub async fn count_attachable(&self, attachment: &FilesToAttach<'_>) -> worker::Result<usize> {
        let counted: Option<CountRow> = self
            .db
            .statement(
                "SELECT count(*) AS count FROM conversation_files
                 WHERE org_id = ?1 AND conversation_id = ?2 AND uploaded_by = ?3
                   AND message_id IS NULL AND id IN (SELECT value FROM json_each(?4))",
                &[
                    D1Type::Text(attachment.conversation.org.as_str()),
                    D1Type::Text(attachment.conversation.id.as_str()),
                    D1Type::Text(attachment.uploader.as_str()),
                    D1Type::Text(&json(attachment.files)?),
                ],
            )?
            .first(None)
            .await?;
        Ok(counted.map_or(0, |row| row.count))
    }

    /// Attaches `attachment.files` to its message, for a batch after the statement writing it:
    /// only its uploader's, in its conversation, attached to no message yet.
    pub fn attach_files(
        &self,
        attachment: &FilesToAttach<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE conversation_files SET message_id = ?4
             WHERE org_id = ?1 AND conversation_id = ?2 AND uploaded_by = ?3
               AND message_id IS NULL AND id IN (SELECT value FROM json_each(?5))",
            &[
                D1Type::Text(attachment.conversation.org.as_str()),
                D1Type::Text(attachment.conversation.id.as_str()),
                D1Type::Text(attachment.uploader.as_str()),
                D1Type::Text(attachment.message.as_str()),
                D1Type::Text(&json(attachment.files)?),
            ],
        )
    }

    /// Reads the file `id` of `org`; `None` when it has none of that id.
    pub async fn read_file(
        &self,
        org: &OrgId,
        id: &MessageFileId,
    ) -> worker::Result<Option<StoredFile>> {
        self.db
            .statement(
                "SELECT id, conversation_id AS conversation, message_id AS message,
                        uploaded_by AS uploadedBy, name, media_type AS mediaType
                 FROM conversation_files WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org.as_str()), D1Type::Text(id.as_str())],
            )?
            .first(None)
            .await
    }
}
