//! Who is in each conversation (`conversation_members`, docs/chat.md §3): a channel's members,
//! who joined it or were added, and a DM's, who it is between. A member leaving the org leaves
//! every conversation with it (the table's key on `members`).

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::conversations::name::GENERAL;
use xsocial_core::ids::{MessageId, OrgId, UserId};

use super::conversation::OrgConversation;
use crate::models::{Db, changes, json, ms};

pub struct ConversationMembers<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A member's id, as a row of `members` reads.
#[derive(Deserialize)]
struct MemberRow {
    user_id: UserId,
}

impl ConversationMembers<'_> {
    /// Adds `members` to `conversation` at `now`, for a batch after the statement making it:
    /// only if it is there, so a channel whose name was taken, or a DM opened already, gets no
    /// one; one already in it stays as they were.
    pub fn add_members(
        &self,
        conversation: &OrgConversation<'_>,
        members: &[UserId],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO conversation_members (org_id, conversation_id, member_id, joined_at)
             SELECT ?1, ?2, value, ?4 FROM json_each(?3)
             WHERE EXISTS (SELECT 1 FROM conversations WHERE org_id = ?1 AND id = ?2)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(conversation.org.as_str()),
                D1Type::Text(conversation.id.as_str()),
                D1Type::Text(&json(members)?),
                ms(now),
            ],
        )
    }

    /// Adds `user` to `#general` of the org of the invitation `invitation` at `now`, for a batch
    /// after the statements making them a member (models/members.rs, `add_by_invitation`): only
    /// if `user` is who accepted it, as their membership is. For an account invitation (no org)
    /// it adds no one.
    pub fn join_general_by_invitation(
        &self,
        invitation: &str,
        user: &UserId,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO conversation_members (org_id, conversation_id, member_id, joined_at)
             SELECT conversations.org_id, conversations.id, ?2, ?3
             FROM invitations JOIN conversations
                 ON conversations.org_id = invitations.org_id
                 AND conversations.kind = 'channel' AND conversations.name = ?4
             WHERE invitations.id = ?1 AND invitations.accepted_by = ?2
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(invitation),
                D1Type::Text(user.as_str()),
                ms(now),
                D1Type::Text(GENERAL),
            ],
        )
    }

    /// Takes `member` out of `conversation`; whether they were in it.
    pub async fn remove_member(
        &self,
        conversation: &OrgConversation<'_>,
        member: &UserId,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM conversation_members
                 WHERE org_id = ?1 AND conversation_id = ?2 AND member_id = ?3",
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    D1Type::Text(member.as_str()),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Marks `reader` as having read `conversation` up to the message `up_to`, and when it was
    /// written, so what came after it is unread; whether the mark moved, false when they aren't
    /// in it or it has no such message. A mark moves back as well as forward ("Mark unread").
    pub async fn mark_read(
        &self,
        conversation: &OrgConversation<'_>,
        reader: &UserId,
        up_to: &MessageId,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE conversation_members SET read_up_to = ?4, read_up_to_at = (
                     SELECT created_at FROM conversation_messages
                     WHERE org_id = ?1 AND conversation_id = ?2 AND id = ?4)
                 WHERE org_id = ?1 AND conversation_id = ?2 AND member_id = ?3
                   AND EXISTS (SELECT 1 FROM conversation_messages
                               WHERE org_id = ?1 AND conversation_id = ?2 AND id = ?4)",
                &[
                    D1Type::Text(conversation.org.as_str()),
                    D1Type::Text(conversation.id.as_str()),
                    D1Type::Text(reader.as_str()),
                    D1Type::Text(up_to.as_str()),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Finds those of `users` who aren't members of `org`, in the order given; none when all
    /// are. Only the org's members are ever in its conversations.
    pub async fn find_outsiders(
        &self,
        org: &OrgId,
        users: &[UserId],
    ) -> worker::Result<Vec<UserId>> {
        let insiders: Vec<MemberRow> = self
            .db
            .statement(
                "SELECT user_id FROM members
                 WHERE org_id = ?1 AND user_id IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org.as_str()), D1Type::Text(&json(users)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(users
            .iter()
            .filter(|user| !insiders.iter().any(|insider| insider.user_id == **user))
            .cloned()
            .collect())
    }
}
