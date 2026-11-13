//! An org's lead tags or company tags, each a name and what it means (the rules on both:
//! packages/core, tagging::check), reached as `db.subject_tags(Subject::Lead)`. The two tables
//! are alike, so one set of queries serves both, naming its tables by [`Tables::of`].

use serde::{Deserialize, Serialize};
use worker::D1Type;
use xsocial_core::tagging::Subject;

use crate::models::{Db, changes, ms};

pub struct SubjectTags<'a> {
    pub(in crate::models) db: &'a Db,
    pub(in crate::models) subject: Subject,
}

/// A lead's or a company's tag.
///
/// ```json
/// { "id": "…", "name": "Decision maker", "description": "Signs off on what their team buys.",
///   "createdBy": "…", "createdAt": 1767225600000, "updatedAt": 1767225600000 }
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubjectTag {
    pub id: String,
    /// "Decision maker"; unique in its org's set whatever its case.
    pub name: String,
    /// What a lead or company must be to get it, which the agent tags by.
    pub description: String,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The tables of a subject's tags: its tags, their links, the table they are put on and the
/// links' column naming it. Fixed texts, never a value bound, so safe to write into a statement.
///
/// | subject | tags           | links               | tagged      | column       |
/// | ------- | -------------- | ------------------- | ----------- | ------------ |
/// | lead    | `lead_tags`    | `lead_tag_links`    | `leads`     | `lead_id`    |
/// | company | `company_tags` | `company_tag_links` | `companies` | `company_id` |
#[derive(Debug, Clone, Copy)]
pub(in crate::models) struct Tables {
    pub tags: &'static str,
    pub links: &'static str,
    pub tagged: &'static str,
    pub column: &'static str,
}

impl Tables {
    pub(in crate::models) fn of(subject: Subject) -> Tables {
        match subject {
            Subject::Lead => Tables {
                tags: "lead_tags",
                links: "lead_tag_links",
                tagged: "leads",
                column: "lead_id",
            },
            Subject::Company => Tables {
                tags: "company_tags",
                links: "company_tag_links",
                tagged: "companies",
                column: "company_id",
            },
        }
    }
}

/// The columns of a [`SubjectTag`], as its fields are named.
const TAG: &str = "id, name, description, created_by AS createdBy, created_at AS createdAt,
                   updated_at AS updatedAt";

impl SubjectTags<'_> {
    /// `org`'s tags of this subject, in the order they were added.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<SubjectTag>> {
        let Tables { tags, .. } = Tables::of(self.subject);
        self.db
            .statement(
                &format!("SELECT {TAG} FROM {tags} WHERE org_id = ?1 ORDER BY created_at, id"),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds a tag to `org` as `id`, by `user` at `now`, its name and description trimmed; `None`
    /// when one is named so already, whatever its case.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        text: Text<'_>,
        user: &str,
        now: i64,
    ) -> worker::Result<Option<SubjectTag>> {
        let Tables { tags, .. } = Tables::of(self.subject);
        self.db
            .statement(
                &format!(
                    "INSERT INTO {tags} (id, org_id, name, description, created_by, created_at,
                                         updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                     ON CONFLICT (org_id, name) DO NOTHING
                     RETURNING {TAG}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(text.name.trim()),
                    D1Type::Text(text.description.trim()),
                    D1Type::Text(user),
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
        text: Text<'_>,
        now: i64,
    ) -> worker::Result<Option<SubjectTag>> {
        let Tables { tags, .. } = Tables::of(self.subject);
        self.db
            .statement(
                &format!(
                    "UPDATE OR IGNORE {tags} SET name = ?3, description = ?4, updated_at = ?5
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {TAG}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(text.name.trim()),
                    D1Type::Text(text.description.trim()),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Removes `org`'s tag `id`, taking it off all it was on; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let Tables { tags, .. } = Tables::of(self.subject);
        let result = self
            .db
            .statement(
                &format!("DELETE FROM {tags} WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}

/// A tag's name and description, as given (each trimmed as stored).
#[derive(Debug, Clone, Copy)]
pub struct Text<'a> {
    pub name: &'a str,
    pub description: &'a str,
}
