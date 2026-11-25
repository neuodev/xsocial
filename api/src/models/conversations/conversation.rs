//! The org's conversations (`conversations`, docs/chat.md §3): its channels, each named, and its
//! DMs, each found by its members' key. Every read answers core's `Conversation`, its members'
//! ids gathered from `conversation_members` (members.rs).

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::conversations::access::ChannelAccess;
use xsocial_core::conversations::conversation::Conversation;
use xsocial_core::conversations::kind::ConversationKind;
use xsocial_core::ids::{ConversationId, OrgId, UserId};

use crate::models::{Db, changes, ms};

pub struct Conversations<'a> {
    pub(in crate::models) db: &'a Db,
}

/// The columns a conversation is read with: its own, and its members' ids, sorted, gathered as
/// one JSON text (`["u1","u2"]`).
const CONVERSATION_COLUMNS: &str = "conversations.id, conversations.kind, conversations.name,
    conversations.topic, conversations.access,
    (SELECT json_group_array(member_id) FROM (
        SELECT member_id FROM conversation_members
        WHERE conversation_members.conversation_id = conversations.id
        ORDER BY member_id
    )) AS members,
    conversations.created_by AS createdBy, conversations.created_at AS createdAt,
    conversations.archived_at AS archivedAt";

/// A conversation in its org: which one a query is about.
pub struct OrgConversation<'a> {
    pub org: &'a OrgId,
    pub id: &'a ConversationId,
}

/// A channel to make, `#general` too, its creator added apart (members.rs, `add_members`).
pub struct NewChannel<'a> {
    pub org: &'a OrgId,
    pub id: &'a ConversationId,
    /// Its name, made by core's `make_channel_name`.
    pub name: &'a str,
    /// What it is for, trimmed; `None` for nothing.
    pub topic: Option<&'a str>,
    pub access: ChannelAccess,
    pub creator: &'a UserId,
}

/// A DM to open, its members added apart (members.rs, `add_members`).
pub struct NewDirect<'a> {
    pub org: &'a OrgId,
    pub id: &'a ConversationId,
    /// Its members' key, made by core's `make_direct_key`.
    pub key: &'a str,
    pub opener: &'a UserId,
}

/// A conversation as a row reads, before its members' JSON text is read as a list.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationRow {
    id: ConversationId,
    kind: ConversationKind,
    name: Option<String>,
    topic: Option<String>,
    access: Option<ChannelAccess>,
    /// Its members' ids as JSON text: `["u1","u2"]`.
    members: String,
    created_by: UserId,
    created_at: i64,
    archived_at: Option<i64>,
}

impl ConversationRow {
    /// Turns the row into core's `Conversation`, its members' JSON text read as their ids; an
    /// error for a text that isn't a list of ids, which the query never makes.
    fn parse_conversation(self) -> worker::Result<Conversation> {
        let members: Vec<UserId> = serde_json::from_str(&self.members).map_err(|error| {
            worker::Error::RustError(format!("a conversation's members: {error}"))
        })?;
        Ok(Conversation {
            id: self.id,
            kind: self.kind,
            name: self.name,
            topic: self.topic,
            access: self.access,
            members,
            created_by: self.created_by,
            created_at: self.created_at,
            archived_at: self.archived_at,
        })
    }
}

impl Conversations<'_> {
    /// Makes the channel `channel` at `now`, for a batch: nothing when its name is taken in its
    /// org, which the caller tells by reading it after (`read_conversation`), as its members are added only
    /// to a channel that is there.
    pub fn add_channel(
        &self,
        channel: &NewChannel<'_>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO conversations (id, org_id, kind, name, topic, access, direct_key,
                                        created_by, created_at, updated_at, archived_at)
             VALUES (?1, ?2, 'channel', ?3, ?4, ?5, NULL, ?6, ?7, ?7, NULL)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(channel.id.as_str()),
                D1Type::Text(channel.org.as_str()),
                D1Type::Text(channel.name),
                channel.topic.map_or(D1Type::Null, D1Type::Text),
                D1Type::Text(channel.access.as_str()),
                D1Type::Text(channel.creator.as_str()),
                ms(now),
            ],
        )
    }

    /// Opens the DM `direct` at `now`, for a batch: nothing when its members have one already,
    /// which the caller reads after by its key (`read_direct_by_key`).
    pub fn add_direct(
        &self,
        direct: &NewDirect<'_>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO conversations (id, org_id, kind, name, topic, access, direct_key,
                                        created_by, created_at, updated_at, archived_at)
             VALUES (?1, ?2, 'direct', NULL, NULL, NULL, ?3, ?4, ?5, ?5, NULL)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(direct.id.as_str()),
                D1Type::Text(direct.org.as_str()),
                D1Type::Text(direct.key),
                D1Type::Text(direct.opener.as_str()),
                ms(now),
            ],
        )
    }

    /// Reads the conversation `conversation`, with its members; `None` when its org has none of
    /// that id.
    pub async fn read_conversation(
        &self,
        conversation: &OrgConversation<'_>,
    ) -> worker::Result<Option<Conversation>> {
        let row: Option<ConversationRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations
                     WHERE conversations.org_id = ?1 AND conversations.id = ?2"
                ),
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                ],
            )?
            .first(None)
            .await?;
        row.map(ConversationRow::parse_conversation).transpose()
    }

    /// Reads `org`'s DM of the key `key`, with its members; `None` when those members have none.
    pub async fn read_direct_by_key(
        &self,
        org: &OrgId,
        key: &str,
    ) -> worker::Result<Option<Conversation>> {
        let row: Option<ConversationRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations
                     WHERE conversations.org_id = ?1 AND conversations.direct_key = ?2"
                ),
                &[D1Type::Text(org.as_str()), D1Type::Text(key)],
            )?
            .first(None)
            .await?;
        row.map(ConversationRow::parse_conversation).transpose()
    }

    /// Lists the conversations `member` is in, in `org`, for their sidebar: channels by name,
    /// then DMs, the oldest first.
    pub async fn list_joined_conversations(
        &self,
        org: &OrgId,
        member: &UserId,
    ) -> worker::Result<Vec<Conversation>> {
        let rows: Vec<ConversationRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations
                     JOIN conversation_members AS mine
                         ON mine.conversation_id = conversations.id AND mine.member_id = ?2
                     WHERE conversations.org_id = ?1
                     ORDER BY conversations.kind, conversations.name, conversations.created_at,
                              conversations.id"
                ),
                &[D1Type::Text(org.as_str()), D1Type::Text(member.as_str())],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter()
            .map(ConversationRow::parse_conversation)
            .collect()
    }

    /// Lists the channels `member` may browse in `org`, by name: every public one, joined or
    /// not, and the private ones they are in.
    pub async fn list_browsable_channels(
        &self,
        org: &OrgId,
        member: &UserId,
    ) -> worker::Result<Vec<Conversation>> {
        let rows: Vec<ConversationRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations
                     WHERE conversations.org_id = ?1 AND conversations.kind = 'channel'
                       AND (conversations.access = 'public' OR EXISTS (
                           SELECT 1 FROM conversation_members AS mine
                           WHERE mine.conversation_id = conversations.id AND mine.member_id = ?2
                       ))
                     ORDER BY conversations.name, conversations.id"
                ),
                &[D1Type::Text(org.as_str()), D1Type::Text(member.as_str())],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter()
            .map(ConversationRow::parse_conversation)
            .collect()
    }

    /// Renames the channel `conversation` to `name` at `now`; whether it was, false when another
    /// channel of its org is named so already.
    pub async fn rename_channel(
        &self,
        conversation: &OrgConversation<'_>,
        name: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE OR IGNORE conversations SET name = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    D1Type::Text(name),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Sets the channel `conversation`'s topic to `topic` (`None`: none) at `now`.
    pub async fn set_channel_topic(
        &self,
        conversation: &OrgConversation<'_>,
        topic: Option<&str>,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE conversations SET topic = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    topic.map_or(D1Type::Null, D1Type::Text),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Archives the channel `conversation` at `now`: read still, written no more.
    pub async fn archive_channel(
        &self,
        conversation: &OrgConversation<'_>,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE conversations SET archived_at = ?3, updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND archived_at IS NULL",
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }
}
