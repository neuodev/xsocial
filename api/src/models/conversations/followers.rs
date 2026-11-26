//! Who follows each thread (`thread_followers`, docs/chat.md §3, §5): its root's author, whoever
//! replied or was mentioned in it, and anyone who followed it, each with their read mark in it.

use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{MessageId, UserId};

use super::messages::OrgMessage;
use crate::models::{Db, changes, json};

pub struct ThreadFollowers<'a> {
    pub(in crate::models) db: &'a Db,
}

impl ThreadFollowers<'_> {
    /// Has `members` follow the thread of `root`, for a batch after a reply or a mention lands:
    /// only those who are members of its org, each once; one following already keeps their mark.
    pub fn follow_thread(
        &self,
        root: &OrgMessage<'_>,
        members: &[UserId],
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO thread_followers (org_id, root_id, member_id, read_up_to, read_up_to_at)
             SELECT ?1, ?2, value, NULL, NULL FROM json_each(?3)
             WHERE value IN (SELECT user_id FROM members WHERE org_id = ?1)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(root.org.as_str()),
                D1Type::Text(root.id.as_str()),
                D1Type::Text(&json(members)?),
            ],
        )
    }

    /// Stops `member` following the thread of `root`; whether they were.
    pub async fn unfollow_thread(
        &self,
        root: &OrgMessage<'_>,
        member: &UserId,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM thread_followers WHERE org_id = ?1 AND root_id = ?2 AND member_id = ?3",
                &[
                    D1Type::Text(root.org.as_str()),
                    D1Type::Text(root.id.as_str()),
                    D1Type::Text(member.as_str()),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Marks `follower` as having read the thread of `root` up to its reply `up_to`, and when it
    /// was written; whether the mark moved, false when they don't follow it or it has no such
    /// reply.
    pub async fn mark_thread_read(
        &self,
        root: &OrgMessage<'_>,
        follower: &UserId,
        up_to: &MessageId,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE thread_followers SET read_up_to = ?4, read_up_to_at = (
                     SELECT created_at FROM conversation_messages
                     WHERE org_id = ?1 AND thread_id = ?2 AND id = ?4)
                 WHERE org_id = ?1 AND root_id = ?2 AND member_id = ?3
                   AND EXISTS (SELECT 1 FROM conversation_messages
                               WHERE org_id = ?1 AND thread_id = ?2 AND id = ?4)",
                &[
                    D1Type::Text(root.org.as_str()),
                    D1Type::Text(root.id.as_str()),
                    D1Type::Text(follower.as_str()),
                    D1Type::Text(up_to.as_str()),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
