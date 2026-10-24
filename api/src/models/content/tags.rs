//! The org's content tags (`content_tags`): names its members give their ideas (and, in later
//! stages, refs, assets and publications), apart from the activity tags (models/tags.rs).

use serde::{Deserialize, Serialize};
use worker::D1Type;

use crate::models::{Db, changes, json, ms};

pub struct ContentTags<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A content tag. In JSON: `{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentTag {
    pub id: String,
    /// Unique in its org whatever its case.
    pub name: String,
    pub created_at: i64,
}

const TAG: &str = "id, name, created_at AS createdAt";

#[derive(Deserialize)]
struct Id {
    id: String,
}

impl ContentTags<'_> {
    /// `org`'s content tags, by name, whatever its case.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<ContentTag>> {
        self.db
            .statement(
                &format!(
                    "SELECT {TAG} FROM content_tags WHERE org_id = ?1
                     ORDER BY name COLLATE NOCASE, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds the tag `name` (trimmed) to `org` as `id` at `now`; `None` when one is named so
    /// already, whatever its case.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<ContentTag>> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4)
                     ON CONFLICT (org_id, name) DO NOTHING
                     RETURNING {TAG}"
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

    /// Renames `org`'s tag `id` to `name` (trimmed) at `now`; `None` when there is no such tag,
    /// or another is named so already.
    pub async fn rename(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<ContentTag>> {
        self.db
            .statement(
                &format!(
                    "UPDATE OR IGNORE content_tags SET name = ?3, updated_at = ?4
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {TAG}"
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

    /// Whether `org` has the tag `id`.
    pub async fn exists(&self, org: &str, id: &str) -> worker::Result<bool> {
        Ok(self.missing(org, &[id.to_string()]).await?.is_empty())
    }

    /// Removes `org`'s tag `id`, and takes it off every idea that has it; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM content_tags WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Those of `ids` that are none of `org`'s tags, in the order given; none when all are.
    pub async fn missing(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        let known: Vec<Id> = self
            .db
            .statement(
                "SELECT id FROM content_tags
                 WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter(|id| !known.iter().any(|known| known.id == **id))
            .cloned()
            .collect())
    }
}
