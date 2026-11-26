//! Whom each message mentions (`conversation_mentions`, docs/chat.md §3): written as the message
//! is, again as it is edited, for the "Mentions" list and the badges (unread.rs).

use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::UserId;

use super::messages::OrgMessage;
use crate::models::{Db, json};

pub struct Mentions<'a> {
    pub(in crate::models) db: &'a Db,
}

impl Mentions<'_> {
    /// Replaces whom `message` mentions with `members`, for a batch after the statement writing
    /// or editing it: two statements, the old taken out and the new put in.
    pub fn replace_mentions(
        &self,
        message: &OrgMessage<'_>,
        members: &[UserId],
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let cleared = self.db.statement(
            "DELETE FROM conversation_mentions WHERE org_id = ?1 AND message_id = ?2",
            &[
                D1Type::Text(message.org.as_str()),
                D1Type::Text(message.id.as_str()),
            ],
        )?;
        let written = self.db.statement(
            "INSERT INTO conversation_mentions (org_id, message_id, member_id)
             SELECT ?1, ?2, value FROM json_each(?3) WHERE true
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(message.org.as_str()),
                D1Type::Text(message.id.as_str()),
                D1Type::Text(&json(members)?),
            ],
        )?;
        Ok([cleared, written])
    }
}
