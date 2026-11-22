//! Which of an org's lead tags each lead has, and company tags each company: changed for many at
//! once (packages/core, `Retagging`), set as a whole or some added and some taken off, reached as
//! `db.subject_tag_links(Subject::Company)`. Every list goes in as one JSON text read with
//! `json_each`, so a batch of 500 leads binds 3 values, far under D1's 100.

use worker::{D1PreparedStatement, D1Type};
use xsocial_core::retagging::Retagging;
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

    /// Changes the tags of `org`'s leads or companies `tagged` (the caller checks they are the
    /// org's, [`existing`](Self::existing), and the tags too, [`unknown`](Self::unknown)): two
    /// statements, for the caller to run in one batch.
    ///
    /// | change                     | first                       | then                  |
    /// | -------------------------- | --------------------------- | --------------------- |
    /// | `Set([a])`                 | every tag taken off         | a put on              |
    /// | `Edit { add: [a], remove: [b] }` | b taken off           | a put on, where not   |
    pub fn change(
        &self,
        org: &str,
        tagged: &[String],
        retagging: &Retagging,
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let tagged = json(tagged)?;
        Ok(match retagging {
            Retagging::Set(ids) => [self.off_all(org, &tagged)?, self.on(org, &tagged, ids)?],
            Retagging::Edit { add, remove } => {
                [self.off(org, &tagged, remove)?, self.on(org, &tagged, add)?]
            }
        })
    }

    // Takes every tag off the leads or companies in `tagged`, a JSON list of their ids.
    fn off_all(&self, org: &str, tagged: &str) -> worker::Result<D1PreparedStatement> {
        let Tables { links, column, .. } = Tables::of(self.subject);
        self.db.statement(
            &format!(
                "DELETE FROM {links}
                 WHERE org_id = ?1 AND {column} IN (SELECT value FROM json_each(?2))"
            ),
            &[D1Type::Text(org), D1Type::Text(tagged)],
        )
    }

    // Takes the tags `ids` off the leads or companies in `tagged`, a JSON list of their ids.
    fn off(&self, org: &str, tagged: &str, ids: &[String]) -> worker::Result<D1PreparedStatement> {
        let Tables { links, column, .. } = Tables::of(self.subject);
        self.db.statement(
            &format!(
                "DELETE FROM {links}
                 WHERE org_id = ?1 AND {column} IN (SELECT value FROM json_each(?2))
                   AND tag_id IN (SELECT value FROM json_each(?3))"
            ),
            &[
                D1Type::Text(org),
                D1Type::Text(tagged),
                D1Type::Text(&json(ids)?),
            ],
        )
    }

    // Puts the tags `ids` on the leads or companies in `tagged`, a JSON list of their ids, each
    // once: a tag one has already stays as it is (`OR IGNORE`). Only the org's own of both are
    // joined, so a lead or company gone meanwhile is passed over rather than refused.
    fn on(&self, org: &str, tagged: &str, ids: &[String]) -> worker::Result<D1PreparedStatement> {
        let Tables {
            tags,
            links,
            tagged: table,
            column,
        } = Tables::of(self.subject);
        self.db.statement(
            &format!(
                "INSERT OR IGNORE INTO {links} (org_id, {column}, tag_id)
                 SELECT ?1, subjects.id, tags.id FROM {table} subjects
                 JOIN {tags} tags ON tags.org_id = ?1
                 WHERE subjects.org_id = ?1 AND subjects.id IN (SELECT value FROM json_each(?2))
                   AND tags.id IN (SELECT value FROM json_each(?3))"
            ),
            &[
                D1Type::Text(org),
                D1Type::Text(tagged),
                D1Type::Text(&json(ids)?),
            ],
        )
    }

    /// Of `ids`, those that are `org`'s leads (not removed) or companies, in no order: a batch
    /// changes those, and names the others missing.
    pub async fn existing(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        #[derive(serde::Deserialize)]
        struct Row {
            id: String,
        }
        let Tables { tagged: table, .. } = Tables::of(self.subject);
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT id FROM {table}
                     WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2)) {}",
                    kept(self.subject)
                ),
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }

    /// Whether `org` has the lead or company `tagged` (a lead not removed).
    pub async fn exists(&self, org: &str, tagged: &str) -> worker::Result<bool> {
        let Tables { tagged: table, .. } = Tables::of(self.subject);
        let found: Option<serde_json::Value> = self
            .db
            .statement(
                &format!(
                    "SELECT 1 AS found FROM {table} WHERE org_id = ?1 AND id = ?2 {}",
                    kept(self.subject)
                ),
                &[D1Type::Text(org), D1Type::Text(tagged)],
            )?
            .first(None)
            .await?;
        Ok(found.is_some())
    }
}

/// What keeps a lead or company among the org's: a lead not removed (only leads are removed by a
/// mark; a company is deleted), as a condition to add to a statement's `WHERE`.
fn kept(subject: Subject) -> &'static str {
    match subject {
        Subject::Lead => "AND removed_at IS NULL",
        Subject::Company => "",
    }
}
