//! Orgs: the leads, their activities and everything collected about them belong to one, and
//! its members work them together (docs/cloud.md, §2).

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::members::Role;
use super::{Db, ms};

pub struct Orgs<'a> {
    pub(super) db: &'a Db,
}

/// An org, as one of its members sees it: with their own role in it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joined {
    pub id: String,
    pub name: String,
    pub role: Role,
}

impl Orgs<'_> {
    /// Adds the org `id`, named `name`, at `now`; its creator joins it as admin in the same batch
    /// (`members().add_admin`).
    pub fn add(&self, id: &str, name: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO orgs (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            &[D1Type::Text(id), D1Type::Text(name), ms(now)],
        )
    }

    /// The orgs `user` belongs to, with their role in each, by name.
    pub async fn of_user(&self, user: &str) -> worker::Result<Vec<Joined>> {
        self.db
            .statement(
                "SELECT orgs.id, orgs.name, members.role
                 FROM members JOIN orgs ON orgs.id = members.org_id
                 WHERE members.user_id = ?1
                 ORDER BY orgs.name COLLATE NOCASE, orgs.id",
                &[D1Type::Text(user)],
            )?
            .all()
            .await?
            .results()
    }

    /// The org `id` as `user` sees it, if they're a member of it; `None` otherwise, whether it
    /// exists or not.
    pub async fn joined(&self, id: &str, user: &str) -> worker::Result<Option<Joined>> {
        self.db
            .statement(
                "SELECT orgs.id, orgs.name, members.role
                 FROM members JOIN orgs ON orgs.id = members.org_id
                 WHERE members.org_id = ?1 AND members.user_id = ?2",
                &[D1Type::Text(id), D1Type::Text(user)],
            )?
            .first(None)
            .await
    }
}
