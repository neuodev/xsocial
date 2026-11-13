//! Which of an org's lead tags each lead has, and company tags each company: set as a whole,
//! replacing what it had, reached as `db.subject_tag_links(Subject::Company)`.

use worker::{D1PreparedStatement, D1Type};
use xsocial_core::tagging::Subject;

use super::tags::Tables;
use crate::models::{Db, json};

pub struct SubjectTagLinks<'a> {
    pub(in crate::models) db: &'a Db,
    pub(in crate::models) subject: Subject,
}

impl SubjectTagLinks<'_> {
    /// Of `ids`, those that are none of `org`'s tags of this subject, in the order given:
    /// `["t1", "nope"]` → `["nope"]` when only "t1" is one of them.
    pub async fn unknown(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        #[derive(serde::Deserialize)]
        struct Row {
            id: String,
        }
        let Tables { tags, .. } = Tables::of(self.subject);
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT id FROM {tags}
                     WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter(|id| !rows.iter().any(|row| &row.id == *id))
            .cloned()
            .collect())
    }

    /// Sets the tags `org`'s lead or company `tagged` has to exactly `ids`, the org's own (the
    /// caller checks: [`unknown`](Self::unknown)): two statements, the old ones off and the new
    /// on, for the caller to run in one batch.
    pub fn set(
        &self,
        org: &str,
        tagged: &str,
        ids: &[String],
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let Tables {
            tags,
            links,
            column,
            ..
        } = Tables::of(self.subject);
        let off = self.db.statement(
            &format!("DELETE FROM {links} WHERE org_id = ?1 AND {column} = ?2"),
            &[D1Type::Text(org), D1Type::Text(tagged)],
        )?;
        let on = self.db.statement(
            &format!(
                "INSERT INTO {links} (org_id, {column}, tag_id)
                 SELECT ?1, ?2, id FROM {tags}
                 WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?3))"
            ),
            &[
                D1Type::Text(org),
                D1Type::Text(tagged),
                D1Type::Text(&json(ids)?),
            ],
        )?;
        Ok([off, on])
    }

    /// Whether `org` has the lead or company `tagged` (a lead not removed).
    pub async fn exists(&self, org: &str, tagged: &str) -> worker::Result<bool> {
        let Tables { tagged: table, .. } = Tables::of(self.subject);
        // Only leads are removed by a mark; a company is deleted.
        let kept = match self.subject {
            Subject::Lead => "AND removed_at IS NULL",
            Subject::Company => "",
        };
        let found: Option<serde_json::Value> = self
            .db
            .statement(
                &format!("SELECT 1 AS found FROM {table} WHERE org_id = ?1 AND id = ?2 {kept}"),
                &[D1Type::Text(org), D1Type::Text(tagged)],
            )?
            .first(None)
            .await?;
        Ok(found.is_some())
    }
}
