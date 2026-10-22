//! Memberships: a user in an org, as an admin or a member. Only joining by invitation for now;
//! the org routes (stage 5, docs/cloud.md) add the rest.

use worker::{D1PreparedStatement, D1Type};

use super::{Db, ms};

pub struct Members<'a> {
    pub(super) db: &'a Db,
}

impl Members<'_> {
    /// Makes `user` a member of the org of the invitation `invitation`, with its role, at `now`.
    /// For an account invitation (no org) it adds nothing.
    pub fn add_by_invitation(
        &self,
        invitation: &str,
        user: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO members (org_id, user_id, role, created_at, updated_at)
             SELECT org_id, ?2, role, ?3, ?3 FROM invitations
             WHERE id = ?1 AND org_id IS NOT NULL",
            &[D1Type::Text(invitation), D1Type::Text(user), ms(now)],
        )
    }
}
