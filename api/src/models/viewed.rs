//! The changed files of a pull request each member marked viewed (`pull_views`,
//! 0048_views.sql): by the pull request and the file's path, each with the hash of what its change
//! was when marked, which src/diffs/views.rs compares with the change a diff reads now.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, json, ms, number};

pub struct Viewed<'a> {
    pub(super) db: &'a Db,
}

/// A file marked viewed: its path, and the hash of its change when marked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mark {
    pub path: String,
    pub change: String,
}

/// A pull request: the org's repository it is on (its id), and its number.
pub type Pull<'a> = (&'a str, u32);

impl Viewed<'_> {
    /// What `member` marked viewed on `org`'s pull request `pull`.
    pub async fn of(
        &self,
        org: &str,
        (repository, pull): Pull<'_>,
        member: &str,
    ) -> worker::Result<Vec<Mark>> {
        self.db
            .statement(
                "SELECT path, change FROM pull_views
                 WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3 AND user_id = ?4",
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                    D1Type::Text(member),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Marks `marks` viewed by `member` on `org`'s pull request `pull` at `now`, in one
    /// statement: a file marked before takes its change now.
    pub async fn mark(
        &self,
        org: &str,
        (repository, pull): Pull<'_>,
        member: &str,
        (marks, now): (&[Mark], i64),
    ) -> worker::Result<()> {
        let rows = json(marks)?;
        self.db
            .statement(
                "INSERT INTO pull_views (org_id, repository_id, number, user_id, path, change,
                                         viewed_at)
                 SELECT ?1, ?2, ?3, ?4, value ->> 'path', value ->> 'change', ?5
                 FROM json_each(?6) WHERE true
                 ON CONFLICT (org_id, repository_id, number, user_id, path)
                 DO UPDATE SET change = excluded.change, viewed_at = excluded.viewed_at",
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                    D1Type::Text(member),
                    ms(now),
                    D1Type::Text(&rows),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Unmarks the files at `paths` for `member` on `org`'s pull request `pull`.
    pub async fn unmark(
        &self,
        org: &str,
        (repository, pull): Pull<'_>,
        member: &str,
        paths: &[String],
    ) -> worker::Result<()> {
        let paths = json(paths)?;
        self.db
            .statement(
                "DELETE FROM pull_views
                 WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3 AND user_id = ?4
                   AND path IN (SELECT value FROM json_each(?5))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                    D1Type::Text(member),
                    D1Type::Text(&paths),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }
}
