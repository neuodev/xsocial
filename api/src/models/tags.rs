//! An org's tags, each a name and what it means, which Claude attaches to the activities whose
//! meaning fits (the rules on names and descriptions: packages/core, tags::check). See
//! migrations/0002_leads.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::proposals::{Holding, guarded, held};
use super::{Db, changes, json, ms};

pub struct Tags<'a> {
    pub(super) db: &'a Db,
}

/// A tag, as the desktop's `Tag` (desktop/src-tauri/src/models/tags.rs).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    /// "Job post"; unique in its org whatever its case.
    pub name: String,
    pub description: String,
    /// Its place among the tags ranked by interest, 0 the highest; `None` when not ranked.
    pub priority: Option<u32>,
    pub created_at: i64,
}

const TAG: &str = "id, name, description, priority, created_at AS createdAt";

impl Tags<'_> {
    /// `org`'s tags, in the order they were added: the order Claude reads them in.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Tag>> {
        self.db
            .statement(
                &format!("SELECT {TAG} FROM tags WHERE org_id = ?1 ORDER BY created_at, id"),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds a tag to `org` as `id` at `now`, its name and description trimmed; `None` when one is
    /// named so already, whatever its case.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        name: &str,
        description: &str,
        now: i64,
    ) -> worker::Result<Option<Tag>> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO tags (id, org_id, name, description, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                     ON CONFLICT (org_id, name) DO NOTHING
                     RETURNING {TAG}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(name.trim()),
                    D1Type::Text(description.trim()),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Renames and redescribes `org`'s tag `id` at `now`; `None` when there's no such tag, or
    /// another is named so already.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        name: &str,
        description: &str,
        now: i64,
    ) -> worker::Result<Option<Tag>> {
        self.db
            .statement(
                &format!(
                    "UPDATE OR IGNORE tags SET name = ?3, description = ?4, updated_at = ?5
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {TAG}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(name.trim()),
                    D1Type::Text(description.trim()),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Ranks `org`'s tags in the order of `ids`, the first highest, and every other unranked, at
    /// `now`, in one statement. The ids must be the org's, each once (the caller checks:
    /// [`ranking_problem`]).
    pub async fn prioritize(&self, org: &str, ids: &[String], now: i64) -> worker::Result<()> {
        let ids = serde_json::to_string(ids)
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        self.db
            .statement(
                "UPDATE tags SET priority = (SELECT key FROM json_each(?2) WHERE value = tags.id),
                                 updated_at = ?3
                 WHERE org_id = ?1",
                &[D1Type::Text(org), D1Type::Text(&ids), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Removes `org`'s tag `id`; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM tags WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Sets the tags `org`'s activity `activity` has to exactly `ids`, as Claude attached them
    /// with proposal `proposal`'s answer, replacing any it had: two statements, the old ones off
    /// and the new on, only while `holding` holds ([`held`]), for the writer's batch. An id that
    /// is none of the org's tags (removed while Claude was writing) is skipped rather than
    /// failing the rest, as the desktop does (`Tags::attach`).
    pub fn attach(
        &self,
        org: &str,
        proposal: &str,
        holding: Holding,
        activity: &str,
        ids: &[String],
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let rows = json(ids)?;
        let guard = held(holding);
        let [org_value, proposal_value, holding_value] = guarded(org, proposal, &holding);
        let off = self.db.statement(
            &format!(
                "DELETE FROM activity_tags WHERE org_id = ?1 AND activity_id = ?4 AND {guard}"
            ),
            &[
                org_value,
                proposal_value,
                holding_value,
                D1Type::Text(activity),
            ],
        )?;
        let [org_value, proposal_value, holding_value] = guarded(org, proposal, &holding);
        let on = self.db.statement(
            &format!(
                "INSERT INTO activity_tags (org_id, activity_id, tag_id)
                 SELECT ?1, ?4, tags.id FROM json_each(?5)
                 JOIN tags ON tags.org_id = ?1 AND tags.id = json_each.value
                 WHERE {guard}
                 ON CONFLICT (activity_id, tag_id) DO NOTHING"
            ),
            &[
                org_value,
                proposal_value,
                holding_value,
                D1Type::Text(activity),
                D1Type::Text(&rows),
            ],
        )?;
        Ok([off, on])
    }
}

/// Why `ids` can't rank `tags`, or `None` when each is one of them, given once.
///
/// | tags  | ids          | result                                |
/// | ----- | ------------ | ------------------------------------- |
/// | a, b  | `[b, a]`     | `None`                                |
/// | a, b  | `[]`         | `None`: every tag unranked            |
/// | a, b  | `[a, a]`     | `"…given twice…"`                     |
/// | a, b  | `[c]`        | `"…no tag…"`                          |
pub fn ranking_problem(tags: &[Tag], ids: &[String]) -> Option<&'static str> {
    if ids.iter().any(|id| !tags.iter().any(|tag| &tag.id == id)) {
        return Some("A tag to rank isn't one of the org's.");
    }
    let mut seen: Vec<&String> = ids.iter().collect();
    seen.sort();
    seen.dedup();
    if seen.len() != ids.len() {
        return Some("A tag to rank is given twice.");
    }
    None
}

impl Tags<'_> {
    /// Puts exactly the tags `ids` of `org`'s on its activity `activity`, in place of those it
    /// had, as its lead's owner asked; an id not of the org's tags is left out. For the caller's
    /// batch: the old ones off, then the new ones on.
    pub fn set_on(
        &self,
        org: &str,
        activity: &str,
        ids: &[String],
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let rows = json(ids)?;
        let off = self.db.statement(
            "DELETE FROM activity_tags WHERE org_id = ?1 AND activity_id = ?2",
            &[D1Type::Text(org), D1Type::Text(activity)],
        )?;
        let on = self.db.statement(
            "INSERT INTO activity_tags (org_id, activity_id, tag_id)
             SELECT ?1, ?2, id FROM tags
             WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?3))",
            &[
                D1Type::Text(org),
                D1Type::Text(activity),
                D1Type::Text(&rows),
            ],
        )?;
        Ok([off, on])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str) -> Tag {
        Tag {
            id: id.into(),
            name: id.to_uppercase(),
            description: "x".into(),
            priority: None,
            created_at: 1,
        }
    }

    #[test]
    fn ranks_the_orgs_tags_each_once() {
        let tags = [tag("a"), tag("b")];
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();

        assert_eq!(ranking_problem(&tags, &ids(&["b", "a"])), None);
        assert_eq!(ranking_problem(&tags, &[]), None);
        assert!(ranking_problem(&tags, &ids(&["a", "a"])).is_some());
        assert!(ranking_problem(&tags, &ids(&["c"])).is_some());
    }
}
