//! The org's issue labels (`issue_labels`): its names for kinds of issues ("Bug", "Design"),
//! apart from the leads' tags (models/tags.rs) and the content tags (models/content/tags.rs).

use serde::Deserialize;
use worker::D1Type;
pub use xsocial_core::issues::label::IssueLabel;

use crate::models::{Db, changes, json, ms};

pub struct IssueLabels<'a> {
    pub(in crate::models) db: &'a Db,
}

const LABEL: &str = "id, name, created_at AS createdAt";

#[derive(Deserialize)]
struct Id {
    id: String,
}

impl IssueLabels<'_> {
    /// `org`'s labels, by name, whatever its case.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<IssueLabel>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LABEL} FROM issue_labels WHERE org_id = ?1
                     ORDER BY name COLLATE NOCASE, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds the label `name` (trimmed) to `org` as `id` at `now`; `None` when one is named so
    /// already, whatever its case.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<IssueLabel>> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO issue_labels (id, org_id, name, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4)
                     ON CONFLICT (org_id, name) DO NOTHING
                     RETURNING {LABEL}"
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

    /// Renames `org`'s label `id` to `name` (trimmed) at `now`; `None` when there is no such
    /// label, or another is named so already.
    pub async fn rename(
        &self,
        org: &str,
        id: &str,
        name: &str,
        now: i64,
    ) -> worker::Result<Option<IssueLabel>> {
        self.db
            .statement(
                &format!(
                    "UPDATE OR IGNORE issue_labels SET name = ?3, updated_at = ?4
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {LABEL}"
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

    /// Whether `org` has the label `id`.
    pub async fn exists(&self, org: &str, id: &str) -> worker::Result<bool> {
        Ok(self.missing(org, &[id.to_string()]).await?.is_empty())
    }

    /// Removes `org`'s label `id`, and takes it off every issue that has it; whether there was
    /// one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM issue_labels WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Those of `ids` that are none of `org`'s labels, in the order given; none when all are.
    pub async fn missing(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        let known: Vec<Id> = self
            .db
            .statement(
                "SELECT id FROM issue_labels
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
