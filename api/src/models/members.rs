//! Memberships: a user in an org, as an admin or a member (docs/cloud.md, §2). An org always
//! keeps at least one admin: the statements that demote or remove one hold that rule themselves,
//! in the same statement as the change, so two admins demoting each other at the same moment
//! can't leave an org with none.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::text_enum;

use super::{Db, changes, ms};

/// What a member may do in their org. An admin sets the org's secrets and budget, invites and
/// removes members, and reassigns leads; a member works their own leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Admin,
    Member,
}

text_enum!(Role {
    Admin => "admin",
    Member => "member",
});

pub struct Members<'a> {
    pub(super) db: &'a Db,
}

/// A member, as their org's list shows them.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    pub email: String,
    /// What the org sees them by: "Jane Doe" (users.rs).
    pub name: String,
    /// When their picture was last set, the `v` of its address; `None`: their initials show.
    pub picture_at: Option<i64>,
    pub role: Role,
    /// When they joined.
    pub created_at: i64,
}

/// Why a change to a membership didn't happen.
#[derive(Debug, PartialEq, Eq)]
pub enum Unchanged {
    /// There's no such member in the org.
    NotAMember,
    /// They're the org's last admin, whom it can't lose.
    LastAdmin,
}

/// `AND` this, in a statement on the membership `?1`/`?2` (org, user): true unless that member
/// is the org's last admin.
const NOT_LAST_ADMIN: &str = "(role <> 'admin'
     OR (SELECT count(*) FROM members AS others WHERE others.org_id = ?1 AND others.role = 'admin') > 1)";

impl Members<'_> {
    /// Makes `user` a member of the org of the invitation `invitation`, with its role, at `now`:
    /// only if `user` is who accepted it, so in a batch after `invitations().accept`, only the
    /// one who claimed the invitation joins. For an account invitation (no org) it adds nothing.
    /// The same person accepting on two devices at once joins once: the second finds the
    /// membership there and leaves it.
    pub fn add_by_invitation(
        &self,
        invitation: &str,
        user: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO members (org_id, user_id, role, created_at, updated_at)
             SELECT org_id, ?2, role, ?3, ?3 FROM invitations
             WHERE id = ?1 AND org_id IS NOT NULL AND accepted_by = ?2
             ON CONFLICT (org_id, user_id) DO NOTHING",
            &[D1Type::Text(invitation), D1Type::Text(user), ms(now)],
        )
    }

    /// Makes `user` the admin of `org`, which they just created.
    pub fn add_admin(
        &self,
        org: &str,
        user: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO members (org_id, user_id, role, created_at, updated_at)
             VALUES (?1, ?2, 'admin', ?3, ?3)",
            &[D1Type::Text(org), D1Type::Text(user), ms(now)],
        )
    }

    /// `user`'s role in `org`; `None` if they aren't a member.
    pub async fn role(&self, org: &str, user: &str) -> worker::Result<Option<Role>> {
        self.db
            .statement(
                "SELECT role FROM members WHERE org_id = ?1 AND user_id = ?2",
                &[D1Type::Text(org), D1Type::Text(user)],
            )?
            .first(Some("role"))
            .await
    }

    /// Whether the account `email` is a member of `org`.
    pub async fn has_email(&self, org: &str, email: &str) -> worker::Result<bool> {
        let role: Option<Role> = self
            .db
            .statement(
                "SELECT members.role FROM members JOIN users ON users.id = members.user_id
                 WHERE members.org_id = ?1 AND users.email = ?2",
                &[D1Type::Text(org), D1Type::Text(email)],
            )?
            .first(Some("role"))
            .await?;
        Ok(role.is_some())
    }

    /// `org`'s members, in the order they joined.
    pub async fn of_org(&self, org: &str) -> worker::Result<Vec<Member>> {
        self.db
            .statement(
                "SELECT members.user_id AS userId, users.email, users.name,
                        users.picture_at AS pictureAt, members.role,
                        members.created_at AS createdAt
                 FROM members JOIN users ON users.id = members.user_id
                 WHERE members.org_id = ?1
                 ORDER BY members.created_at, members.user_id",
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Gives `user` the role `role` in `org` at `now`, unless it would leave the org with no admin.
    pub async fn set_role(
        &self,
        org: &str,
        user: &str,
        role: Role,
        now: i64,
    ) -> worker::Result<Result<(), Unchanged>> {
        // Making someone an admin never loses one; making an admin a member must not lose the
        // last.
        let keep = if role == Role::Admin {
            "1"
        } else {
            NOT_LAST_ADMIN
        };
        let sql = format!(
            "UPDATE members SET role = ?3, updated_at = ?4
             WHERE org_id = ?1 AND user_id = ?2 AND {keep}"
        );
        let changed = self
            .db
            .statement(
                &sql,
                &[
                    D1Type::Text(org),
                    D1Type::Text(user),
                    D1Type::Text(role.as_str()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        self.explain(org, user, changes(&changed)?).await
    }

    /// Removes `user` from `org`, unless they're its last admin, and unassigns the issues they
    /// had there and the projects they led, in one batch.
    pub async fn remove(&self, org: &str, user: &str) -> worker::Result<Result<(), Unchanged>> {
        // The removal first: the issues, projects and companies after it are let go only if it
        // removed them, so the last admin, kept, keeps theirs too.
        let sql =
            format!("DELETE FROM members WHERE org_id = ?1 AND user_id = ?2 AND {NOT_LAST_ADMIN}");
        let removed = self
            .db
            .statement(&sql, &[D1Type::Text(org), D1Type::Text(user)])?;
        let unassigned = self.db.issues().unassign_leaver(org, user)?;
        let unled = self.db.projects().unlead_leaver(org, user)?;
        let companies = self.db.companies().unassign_leaver(org, user)?;
        let results = self
            .db
            .batch_results(vec![removed, unassigned, unled, companies])
            .await?;

        // Whether the removal changed a row, from its result, the batch's first.
        let removal = results
            .first()
            .ok_or_else(|| worker::Error::RustError("D1 gave no result for the removal".into()))?;
        self.explain(org, user, changes(removal)?).await
    }

    /// Done if a row changed; otherwise why not: no such member, or the last admin.
    async fn explain(
        &self,
        org: &str,
        user: &str,
        changes: usize,
    ) -> worker::Result<Result<(), Unchanged>> {
        if changes > 0 {
            return Ok(Ok(()));
        }
        Ok(match self.role(org, user).await? {
            None => Err(Unchanged::NotAMember),
            Some(_) => Err(Unchanged::LastAdmin),
        })
    }
}
