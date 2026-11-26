//! What a member hasn't read yet (docs/chat.md, §5), counted from their read marks
//! (`conversation_members`, `thread_followers`) over the messages and mentions after them: a
//! message is unread when it comes after the mark by `(created_at, id)`, or every one when the
//! member has read nothing yet. Their own messages are never unread to them.

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::conversations::unread::{UnreadConversation, UnreadCounts, UnreadThread};
use xsocial_core::ids::{ConversationId, MessageId, OrgId, UserId};

use crate::models::Db;

pub struct Unread<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A conversation's counts as a row reads, each an `i64`, made a `u32` after.
#[derive(Deserialize)]
struct UnreadConversationRow {
    conversation: ConversationId,
    unread: i64,
    mentions: i64,
}

/// A thread's count as a row reads, an `i64`, made a `u32` after.
#[derive(Deserialize)]
struct UnreadThreadRow {
    conversation: ConversationId,
    root: MessageId,
    unread: i64,
}

/// Makes a count read a `u32`, the largest when it is past it (never, in practice).
fn convert_count(count: i64) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

impl Unread<'_> {
    /// Counts what `member` hasn't read in `org`: each conversation they are in with unread
    /// messages (replies shown in it included) or mentions, and each thread they follow with
    /// unread replies; only those with some.
    pub async fn count_unread(&self, org: &OrgId, member: &UserId) -> worker::Result<UnreadCounts> {
        let conversation_rows: Vec<UnreadConversationRow> = self
            .db
            .statement(
                "SELECT * FROM (
                     SELECT mine.conversation_id AS conversation,
                         (SELECT count(*) FROM conversation_messages AS m
                          WHERE m.conversation_id = mine.conversation_id
                            AND (m.thread_id IS NULL OR m.also_in_conversation = 1)
                            AND m.author_id <> mine.member_id AND m.deleted_at IS NULL
                            AND (mine.read_up_to_at IS NULL
                                 OR (m.created_at, m.id) > (mine.read_up_to_at, mine.read_up_to))
                         ) AS unread,
                         (SELECT count(*) FROM conversation_mentions AS x
                          JOIN conversation_messages AS m ON m.id = x.message_id
                          WHERE x.member_id = mine.member_id
                            AND m.conversation_id = mine.conversation_id
                            AND m.author_id <> mine.member_id
                            AND (mine.read_up_to_at IS NULL
                                 OR (m.created_at, m.id) > (mine.read_up_to_at, mine.read_up_to))
                         ) AS mentions
                     FROM conversation_members AS mine
                     WHERE mine.org_id = ?1 AND mine.member_id = ?2
                 ) WHERE unread > 0 OR mentions > 0
                 ORDER BY conversation",
                &[D1Type::Text(org.as_str()), D1Type::Text(member.as_str())],
            )?
            .all()
            .await?
            .results()?;
        let thread_rows: Vec<UnreadThreadRow> = self
            .db
            .statement(
                "SELECT * FROM (
                     SELECT root.conversation_id AS conversation, followed.root_id AS root,
                         (SELECT count(*) FROM conversation_messages AS r
                          WHERE r.thread_id = followed.root_id
                            AND r.author_id <> followed.member_id
                            AND (followed.read_up_to_at IS NULL
                                 OR (r.created_at, r.id)
                                    > (followed.read_up_to_at, followed.read_up_to))
                         ) AS unread
                     FROM thread_followers AS followed
                     JOIN conversation_messages AS root ON root.id = followed.root_id
                     WHERE followed.org_id = ?1 AND followed.member_id = ?2
                 ) WHERE unread > 0
                 ORDER BY conversation, root",
                &[D1Type::Text(org.as_str()), D1Type::Text(member.as_str())],
            )?
            .all()
            .await?
            .results()?;
        Ok(UnreadCounts {
            conversations: conversation_rows
                .into_iter()
                .map(|row| UnreadConversation {
                    conversation: row.conversation,
                    unread: convert_count(row.unread),
                    mentions: convert_count(row.mentions),
                })
                .collect(),
            threads: thread_rows
                .into_iter()
                .map(|row| UnreadThread {
                    conversation: row.conversation,
                    root: row.root,
                    unread: convert_count(row.unread),
                })
                .collect(),
        })
    }
}
