//! An issue's links to its pull requests (`issue_pulls`, 0045_pulls.sql): which PR of which of the
//! org's repositories, who linked it and when. Only the link: the PR itself is read from GitHub
//! (src/issues/pulls.rs), which is the source of truth on it.

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::pulls::MAX_LINKS;

use crate::models::{Db, changes, ms, number};

pub struct IssuePulls<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A link as stored, with its repository's names, read before GitHub is asked about it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub repository_id: String,
    /// "acme", "app": the repository's names, as the org listed it.
    pub owner: String,
    pub name: String,
    pub number: u32,
    pub created_by: String,
    pub created_at: i64,
}

/// Why a link wasn't made.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The issue links to that PR already.
    Linked,
    /// The issue links to [`MAX_LINKS`] PRs already.
    Full,
}

impl IssuePulls<'_> {
    /// `org`'s issue `issue`'s links, in the order they were made, each with its repository's
    /// names: `acme/app#118`, linked first, before `acme/www#7`.
    pub async fn list(&self, org: &str, issue: &str) -> worker::Result<Vec<Link>> {
        self.db
            .statement(
                "SELECT links.repository_id AS repositoryId, repositories.owner,
                        repositories.name, links.number, links.created_by AS createdBy,
                        links.created_at AS createdAt
                 FROM issue_pulls AS links
                 JOIN repositories ON repositories.id = links.repository_id
                 WHERE links.org_id = ?1 AND links.issue_id = ?2
                 ORDER BY links.created_at, links.rowid",
                &[D1Type::Text(org), D1Type::Text(issue)],
            )?
            .all()
            .await?
            .results()
    }

    /// Links `org`'s issue `issue` to PR `number` of its repository `repository`, by `member` at
    /// `now`, unless it links to it already or to [`MAX_LINKS`] PRs: one statement, so two
    /// members linking at once can't go past the limit. The route has checked the issue and the
    /// repository are the org's, and that GitHub has the PR.
    pub async fn add(
        &self,
        org: &str,
        (issue, repository, pull): (&str, &str, u32),
        (member, now): (&str, i64),
    ) -> worker::Result<Result<(), Refused>> {
        // Inserted only while the issue has fewer links than the most, and never twice: a link
        // made already is skipped by the primary key.
        let result = self
            .db
            .statement(
                "INSERT INTO issue_pulls (org_id, issue_id, repository_id, number, created_by,
                                          created_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6
                 WHERE (SELECT count(*) FROM issue_pulls WHERE issue_id = ?2) < ?7
                 ON CONFLICT (issue_id, repository_id, number) DO NOTHING",
                &[
                    D1Type::Text(org),
                    D1Type::Text(issue),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                    D1Type::Text(member),
                    ms(now),
                    D1Type::Integer(MAX_LINKS as i32),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? > 0 {
            return Ok(Ok(()));
        }

        // Nothing inserted: linked already, or full; told apart by whether the link is there.
        let linked = self
            .list(org, issue)
            .await?
            .iter()
            .any(|link| link.repository_id == repository && link.number == pull);
        Ok(Err(if linked {
            Refused::Linked
        } else {
            Refused::Full
        }))
    }

    /// Removes `org`'s issue `issue`'s link to PR `number` of repository `repository`; whether
    /// there was one.
    pub async fn remove(
        &self,
        org: &str,
        (issue, repository, pull): (&str, &str, u32),
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM issue_pulls
                 WHERE org_id = ?1 AND issue_id = ?2 AND repository_id = ?3 AND number = ?4",
                &[
                    D1Type::Text(org),
                    D1Type::Text(issue),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
