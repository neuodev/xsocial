//! The org's GitHub repositories, which its agent reads as the source of truth on its product
//! (the rules on names and what is said of them: packages/core, `github`). See
//! migrations/0035_github.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;
use xsocial_core::github::{MAX_REPOSITORIES, Repository as Named};

use super::{Db, changes, ms, optional};

pub struct Repositories<'a> {
    pub(super) db: &'a Db,
}

/// A repository, as its routes answer it:
///
/// ```json
/// { "id": "…", "owner": "acme", "name": "app", "description": "The desktop app and API",
///   "context": "Features ship as PRs merged into main.", "createdAt": 1791000000000,
///   "updatedAt": 1791000000000 }
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: String,
    /// "acme", in the case it was given.
    pub owner: String,
    /// "app", in the case it was given.
    pub name: String,
    /// What it is: "The desktop app and API".
    pub description: String,
    /// What to know when reading it; `None` for nothing.
    pub context: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const REPOSITORY: &str = "id, owner, name, description, context, created_at AS createdAt, \
                          updated_at AS updatedAt";

/// What is said of a repository, trimmed by the caller as it is stored (core's `check_text`).
pub struct Said<'a> {
    pub description: &'a str,
    /// `None` for nothing to say.
    pub context: Option<&'a str>,
}

/// Why a repository wasn't added.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The org lists one of that owner and name already, whatever its case.
    Listed,
    /// The org lists [`MAX_REPOSITORIES`] already.
    Full,
}

impl Repositories<'_> {
    /// `org`'s repositories, by owner and name: "acme/api" before "acme/app".
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Repository>> {
        self.db
            .statement(
                &format!(
                    "SELECT {REPOSITORY} FROM repositories WHERE org_id = ?1
                     ORDER BY owner, name, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds `named` to `org` as `id`, by `admin` at `now`, unless the org lists it already or
    /// lists [`MAX_REPOSITORIES`]: one statement, so two admins adding at once can't go past
    /// the limit.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        named: &Named,
        said: &Said<'_>,
        (admin, now): (&str, i64),
    ) -> worker::Result<Result<Repository, Refused>> {
        // Inserted only while the org lists fewer than the most, and never twice: a repository
        // listed already (`acme/app` as `Acme/App`) is skipped by its UNIQUE.
        let added: Option<Repository> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO repositories (id, org_id, owner, name, description, context,
                                               created_by, created_at, updated_at)
                     SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8
                     WHERE (SELECT count(*) FROM repositories WHERE org_id = ?2) < ?9
                     ON CONFLICT (org_id, owner, name) DO NOTHING
                     RETURNING {REPOSITORY}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(&named.owner),
                    D1Type::Text(&named.name),
                    D1Type::Text(said.description),
                    optional(said.context),
                    D1Type::Text(admin),
                    ms(now),
                    D1Type::Integer(MAX_REPOSITORIES as i32),
                ],
            )?
            .first(None)
            .await?;
        if let Some(added) = added {
            return Ok(Ok(added));
        }

        // Nothing added: listed already, or the list is full; told apart by whether one of the
        // org's is named so, whatever its case.
        let listed = self.list(org).await?.iter().any(|listed| {
            listed.owner.eq_ignore_ascii_case(&named.owner)
                && listed.name.eq_ignore_ascii_case(&named.name)
        });
        Ok(Err(if listed {
            Refused::Listed
        } else {
            Refused::Full
        }))
    }

    /// Says anew what `org`'s repository `id` is, at `now`; `None` when there's no such one.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        said: &Said<'_>,
        now: i64,
    ) -> worker::Result<Option<Repository>> {
        self.db
            .statement(
                &format!(
                    "UPDATE repositories SET description = ?3, context = ?4, updated_at = ?5
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {REPOSITORY}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(said.description),
                    optional(said.context),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Removes `org`'s repository `id`; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM repositories WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
