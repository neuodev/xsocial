//! The Ideas board's groups (`idea_groups`), left to right by position: the org names them and
//! orders them. An org gets [`STARTING`] the first time its groups are read, and always keeps
//! one: removing a group moves its ideas to the first of the others.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use crate::models::{Db, json, ms, number};

pub struct IdeaGroups<'a> {
    pub(in crate::models) db: &'a Db,
}

/// The groups an org starts with, left to right.
pub const STARTING: [&str; 3] = ["New", "Drafting", "Ready"];

/// A group, with how many ideas it holds. In JSON:
/// `{ "id": "…", "name": "Drafting", "position": 1, "ideas": 4, "createdAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaGroup {
    pub id: String,
    pub name: String,
    pub position: i64,
    pub ideas: i64,
    pub created_at: i64,
}

const GROUP: &str = "id, name, position, created_at AS createdAt,
    (SELECT count(*) FROM ideas WHERE ideas.org_id = idea_groups.org_id
                                AND ideas.group_id = idea_groups.id) AS ideas";

/// What [`IdeaGroups::remove`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Removed {
    /// Gone, its ideas now at the bottom of the group of this id.
    Gone { ideas_to: String },
    /// No such group.
    Missing,
    /// The org's only group, which stays.
    Last,
}

#[derive(Deserialize)]
struct Placed {
    id: String,
}

#[derive(Deserialize)]
struct Bottom {
    position: i64,
}

impl IdeaGroups<'_> {
    /// `org`'s groups, left to right. One with none yet is given [`STARTING`] first, as `ids`
    /// (one id per starting group), at `now`: in one statement, which adds them only while the
    /// org has none, so two first reads never add them twice.
    pub async fn list(
        &self,
        org: &str,
        ids: &[String; 3],
        now: i64,
    ) -> worker::Result<Vec<IdeaGroup>> {
        let starting: Vec<(&String, &str)> = ids.iter().zip(STARTING).collect();
        self.db
            .statement(
                "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
                 SELECT json_extract(value, '$[0]'), ?1, json_extract(value, '$[1]'), key, ?3, ?3
                 FROM json_each(?2)
                 WHERE NOT EXISTS (SELECT 1 FROM idea_groups WHERE org_id = ?1)",
                &[D1Type::Text(org), D1Type::Text(&json(&starting)?), ms(now)],
            )?
            .run()
            .await?;
        self.db
            .statement(
                &format!("SELECT {GROUP} FROM idea_groups WHERE org_id = ?1 ORDER BY position, id"),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// `org`'s group `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<IdeaGroup>> {
        self.db
            .statement(
                &format!("SELECT {GROUP} FROM idea_groups WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Adds the group `name` (trimmed) to the right of `org`'s others, as `id` at `now`; `None`
    /// when one is named so already, whatever its case.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<IdeaGroup>> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
                     VALUES (?1, ?2, ?3,
                             (SELECT coalesce(max(position), -1) + 1 FROM idea_groups
                              WHERE org_id = ?2),
                             ?4, ?4)
                     ON CONFLICT (org_id, name) DO NOTHING
                     RETURNING {GROUP}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(name.trim()),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Renames `org`'s group `id` to `name` (trimmed) at `now`; `None` when there is no such
    /// group, or another is named so already.
    pub async fn rename(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<IdeaGroup>> {
        self.db
            .statement(
                &format!(
                    "UPDATE OR IGNORE idea_groups SET name = ?3, updated_at = ?4
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {GROUP}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(name.trim()),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Orders `org`'s groups as `ids`, left to right, at `now`, in one statement. The ids must be
    /// exactly the org's groups, each once (the caller checks: `order_problem`).
    pub async fn order(&self, org: &str, ids: &[String], now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE idea_groups
                 SET position = (SELECT key FROM json_each(?2) WHERE value = idea_groups.id),
                     updated_at = ?3
                 WHERE org_id = ?1",
                &[D1Type::Text(org), D1Type::Text(&json(ids)?), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Removes `org`'s group `id` at `now`, its ideas moved first, in their order, to the bottom
    /// of the first group left (the leftmost); in one batch. The org's only group stays.
    pub async fn remove(&self, org: &str, id: &str, now: i64) -> worker::Result<Removed> {
        let groups: Vec<Placed> = self
            .db
            .statement(
                "SELECT id FROM idea_groups WHERE org_id = ?1 ORDER BY position, id",
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        if !groups.iter().any(|group| group.id == id) {
            return Ok(Removed::Missing);
        }
        let Some(target) = groups.into_iter().find(|group| group.id != id) else {
            return Ok(Removed::Last);
        };
        // Its ideas in order, and the target's bottom, read first: an UPDATE's subqueries see the
        // rows it already changed, in no set order, so they can't number the ideas themselves.
        let ideas: Vec<String> = self
            .db
            .statement(
                "SELECT id FROM ideas WHERE org_id = ?1 AND group_id = ?2 ORDER BY position, id",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .all()
            .await?
            .results::<Placed>()?
            .into_iter()
            .map(|idea| idea.id)
            .collect();
        let bottom: Option<Bottom> = self
            .db
            .statement(
                "SELECT coalesce(max(position), -1) + 1 AS position FROM ideas
                 WHERE org_id = ?1 AND group_id = ?2",
                &[D1Type::Text(org), D1Type::Text(&target.id)],
            )?
            .first(None)
            .await?;
        let below = bottom.map_or(0, |bottom| bottom.position);
        let moved = self.db.statement(
            "UPDATE ideas
             SET group_id = ?3,
                 position = ?4 + (SELECT key FROM json_each(?5) WHERE value = ideas.id),
                 updated_at = ?6
             WHERE org_id = ?1 AND group_id = ?2 AND id IN (SELECT value FROM json_each(?5))",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(&target.id),
                number(below),
                D1Type::Text(&json(&ideas)?),
                ms(now),
            ],
        )?;
        let removed = self.db.statement(
            "DELETE FROM idea_groups WHERE org_id = ?1 AND id = ?2",
            &[D1Type::Text(org), D1Type::Text(id)],
        )?;
        self.db.batch(vec![moved, removed]).await?;
        Ok(Removed::Gone {
            ideas_to: target.id,
        })
    }
}
