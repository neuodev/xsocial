//! The org's skills (`skills`): what each one's SKILL.md says of it, where it came from, whether
//! it is on, and which version of its archive is in R2 (src/skills.rs). See
//! migrations/0030_skills.sql; the shapes are packages/core's (`skills`), as on the desktop.

use serde::Deserialize;
use worker::D1Type;
pub use xsocial_core::skills::{About, Skill, Source};

use super::{Db, changes, ms, optional};

pub struct Skills<'a> {
    pub(super) db: &'a Db,
}

/// A version of a skill about to be saved, its archive in R2 already: what its SKILL.md says,
/// checked, where it came from, and its archive.
pub struct Version<'a> {
    /// Its archive's id in R2.
    pub id: &'a str,
    /// The member saving it.
    pub member: &'a str,
    pub about: &'a About,
    pub source: Source,
    pub source_url: Option<&'a str>,
    /// Whether its folder holds scripts.
    pub scripts: bool,
    /// Its archive's size, zipped.
    pub bytes: i64,
}

/// A skill as D1 answers it, `enabled` and `scripts` as 0 or 1.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    name: String,
    description: String,
    license: Option<String>,
    compatibility: Option<String>,
    source: Source,
    source_url: Option<String>,
    enabled: i64,
    scripts: i64,
    version: String,
    bytes: i64,
    created_by: String,
    updated_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn skill(self) -> Skill {
        Skill {
            id: self.id,
            about: About {
                name: self.name,
                description: self.description,
                license: self.license,
                compatibility: self.compatibility,
            },
            source: self.source,
            source_url: self.source_url,
            enabled: self.enabled == 1,
            scripts: self.scripts == 1,
            version: self.version,
            bytes: self.bytes,
            created_by: self.created_by,
            updated_by: self.updated_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// A skill's columns.
const SKILL: &str = "id, name, description, license, compatibility, source,
    source_url AS sourceUrl, enabled, scripts, version, bytes, created_by AS createdBy,
    updated_by AS updatedBy, created_at AS createdAt, updated_at AS updatedAt";

impl Skills<'_> {
    /// All of `org`'s skills, by name.
    pub async fn all(&self, org: &str) -> worker::Result<Vec<Skill>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!("SELECT {SKILL} FROM skills WHERE org_id = ?1 ORDER BY name"),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows.into_iter().map(Row::skill).collect())
    }

    /// `org`'s skill `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Skill>> {
        self.one("id", org, id).await
    }

    /// `org`'s skill called `name`, if it has one.
    pub async fn named(&self, org: &str, name: &str) -> worker::Result<Option<Skill>> {
        self.one("name", org, name).await
    }

    // `org`'s skill whose `column` (its id, or its name, each unique in the org) is `value`.
    async fn one(&self, column: &str, org: &str, value: &str) -> worker::Result<Option<Skill>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {SKILL} FROM skills WHERE org_id = ?1 AND {column} = ?2"),
                &[D1Type::Text(org), D1Type::Text(value)],
            )?
            .first(None)
            .await?;
        Ok(row.map(Row::skill))
    }

    /// How many skills `org` has.
    pub async fn count(&self, org: &str) -> worker::Result<usize> {
        #[derive(Deserialize)]
        struct Counted {
            count: usize,
        }
        let counted: Option<Counted> = self
            .db
            .statement(
                "SELECT count(*) AS count FROM skills WHERE org_id = ?1",
                &[D1Type::Text(org)],
            )?
            .first(None)
            .await?;
        Ok(counted.map_or(0, |counted| counted.count))
    }

    /// Adds to `org` the skill `id` at `now`, on, at its first `version`; the skill.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        version: &Version<'_>,
        now: i64,
    ) -> worker::Result<Skill> {
        self.db
            .statement(
                "INSERT INTO skills (id, org_id, created_by, updated_by, name, description,
                                     license, compatibility, source, source_url, enabled,
                                     scripts, version, bytes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?13, ?10, ?11, ?12, ?12)",
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(version.member),
                    D1Type::Text(&version.about.name),
                    D1Type::Text(&version.about.description),
                    optional(version.about.license.as_deref()),
                    optional(version.about.compatibility.as_deref()),
                    D1Type::Text(version.source.as_str()),
                    optional(version.source_url),
                    D1Type::Text(version.id),
                    ms(version.bytes),
                    ms(now),
                    D1Type::Integer(i32::from(version.scripts)),
                ],
            )?
            .run()
            .await?;
        self.find(org, id).await?.ok_or_else(|| {
            worker::Error::RustError(format!("skill {id} was added but is not there"))
        })
    }

    /// Makes `version` the latest of `org`'s skill `id` at `now`, in place of what it said and
    /// where it came from; the skill, or `None` when there is no such skill. Whether it is on
    /// stays as it was.
    pub async fn save(
        &self,
        org: &str,
        id: &str,
        version: &Version<'_>,
        now: i64,
    ) -> worker::Result<Option<Skill>> {
        let result = self
            .db
            .statement(
                "UPDATE skills SET updated_by = ?3, name = ?4, description = ?5, license = ?6,
                                   compatibility = ?7, source = ?8, source_url = ?9,
                                   version = ?10, bytes = ?11, updated_at = ?12, scripts = ?13
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(version.member),
                    D1Type::Text(&version.about.name),
                    D1Type::Text(&version.about.description),
                    optional(version.about.license.as_deref()),
                    optional(version.about.compatibility.as_deref()),
                    D1Type::Text(version.source.as_str()),
                    optional(version.source_url),
                    D1Type::Text(version.id),
                    ms(version.bytes),
                    ms(now),
                    D1Type::Integer(i32::from(version.scripts)),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.find(org, id).await
    }

    /// Turns `org`'s skill `id` on or off at `now`; the skill, or `None` when there is no such
    /// skill.
    pub async fn enable(
        &self,
        org: &str,
        id: &str,
        enabled: bool,
        now: i64,
    ) -> worker::Result<Option<Skill>> {
        let result = self
            .db
            .statement(
                "UPDATE skills SET enabled = ?3, updated_at = ?4 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Integer(i32::from(enabled)),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.find(org, id).await
    }

    /// Forgets `org`'s skill `id`; false when there was none.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM skills WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
