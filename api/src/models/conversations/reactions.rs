//! The emoji members give messages (`conversation_reactions`, docs/chat.md §3), each member's
//! once per emoji: given, or taken back. A message reads them with it (messages.rs).

use worker::D1Type;
use xsocial_core::ids::UserId;

use super::messages::OrgMessage;
use crate::models::{Db, changes, ms};

pub struct Reactions<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A member's emoji on a message.
pub struct GivenReaction<'a> {
    pub message: &'a OrgMessage<'a>,
    pub member: &'a UserId,
    /// The emoji itself: "👍".
    pub emoji: &'a str,
}

impl Reactions<'_> {
    /// Gives `reaction` at `now`; whether it is new, false when the member gave it already.
    pub async fn add_reaction(
        &self,
        reaction: &GivenReaction<'_>,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "INSERT INTO conversation_reactions (org_id, message_id, member_id, emoji,
                                                     created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT DO NOTHING",
                &[
                    D1Type::Text(reaction.message.org.as_str()),
                    D1Type::Text(reaction.message.id.as_str()),
                    D1Type::Text(reaction.member.as_str()),
                    D1Type::Text(reaction.emoji),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Takes `reaction` back; whether there was one to take.
    pub async fn remove_reaction(&self, reaction: &GivenReaction<'_>) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM conversation_reactions
                 WHERE org_id = ?1 AND message_id = ?2 AND member_id = ?3 AND emoji = ?4",
                &[
                    D1Type::Text(reaction.message.org.as_str()),
                    D1Type::Text(reaction.message.id.as_str()),
                    D1Type::Text(reaction.member.as_str()),
                    D1Type::Text(reaction.emoji),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
