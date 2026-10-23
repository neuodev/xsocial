//! What each member keeps for the agent to know them by: the pages they linked to, each saved
//! once as a file, and the files they uploaded, their bytes in R2 (src/knowledge.rs). See
//! migrations/0013_chats.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, changes, ms, optional};

pub struct Knowledge<'a> {
    pub(super) db: &'a Db,
}

/// A link, as the desktop's `Link` (desktop/src-tauri/src/models/links.rs).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub file: String,
    pub fetched_at: i64,
    pub created_at: i64,
}

/// A file a member uploaded, without its bytes.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub name: String,
    pub bytes: i64,
    pub updated_at: i64,
}

/// A link about to be saved, its page fetched.
pub struct NewLink<'a> {
    /// Its id when new; one saved already keeps its own.
    pub id: &'a str,
    pub url: &'a str,
    pub title: Option<&'a str>,
    /// `md` or `pdf`.
    pub extension: &'a str,
    pub fetched_at: i64,
}

const LINK: &str = "id, url, title, file, fetched_at AS fetchedAt, created_at AS createdAt";

impl Knowledge<'_> {
    /// `member`'s links in `org`, the latest added first.
    pub async fn links(&self, org: &str, member: &str) -> worker::Result<Vec<Link>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LINK} FROM links WHERE org_id = ?1 AND member_id = ?2
                     ORDER BY created_at DESC, id"
                ),
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .all()
            .await?
            .results()
    }

    /// `member`'s link `id`; `None` for another's, or none.
    pub async fn link(&self, org: &str, member: &str, id: &str) -> worker::Result<Option<Link>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LINK} FROM links WHERE org_id = ?1 AND member_id = ?2 AND id = ?3"
                ),
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Saves `new` as `member`'s at `now`: a new link, or the one they have of the same address
    /// fetched again (its id kept, its title and file as fetched now).
    pub async fn save_link(
        &self,
        org: &str,
        member: &str,
        new: &NewLink<'_>,
        now: i64,
    ) -> worker::Result<Link> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO links (id, org_id, member_id, url, title, file, fetched_at,
                                        created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?1 || '.' || ?6, ?7, ?8)
                     ON CONFLICT (org_id, member_id, url) DO UPDATE SET
                         title = excluded.title, file = links.id || '.' || ?6,
                         fetched_at = excluded.fetched_at
                     RETURNING {LINK}"
                ),
                &[
                    D1Type::Text(new.id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(new.url),
                    optional(new.title),
                    D1Type::Text(new.extension),
                    ms(new.fetched_at),
                    ms(now),
                ],
            )?
            .first(None)
            .await?
            .ok_or_else(|| worker::Error::RustError("saving a link returned no row".into()))
    }

    /// Forgets `member`'s link `id`; whether there was one.
    pub async fn remove_link(&self, org: &str, member: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM links WHERE org_id = ?1 AND member_id = ?2 AND id = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// `member`'s uploaded files in `org`, by name.
    pub async fn files(&self, org: &str, member: &str) -> worker::Result<Vec<File>> {
        self.db
            .statement(
                "SELECT name, bytes, updated_at AS updatedAt FROM knowledge_files
                 WHERE org_id = ?1 AND member_id = ?2 ORDER BY name",
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .all()
            .await?
            .results()
    }

    /// Whether `member` has the file `name`.
    pub async fn has_file(&self, org: &str, member: &str, name: &str) -> worker::Result<bool> {
        let files: Vec<File> = self
            .db
            .statement(
                "SELECT name, bytes, updated_at AS updatedAt FROM knowledge_files
                 WHERE org_id = ?1 AND member_id = ?2 AND name = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(name)],
            )?
            .all()
            .await?
            .results()?;
        Ok(!files.is_empty())
    }

    /// Records `member`'s file `name`, of `bytes` bytes, at `now`, in the place of one of that
    /// name.
    pub async fn put_file(
        &self,
        org: &str,
        member: &str,
        name: &str,
        bytes: usize,
        now: i64,
    ) -> worker::Result<File> {
        self.db
            .statement(
                "INSERT INTO knowledge_files (org_id, member_id, name, bytes, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (org_id, member_id, name) DO UPDATE SET
                     bytes = excluded.bytes, updated_at = excluded.updated_at
                 RETURNING name, bytes, updated_at AS updatedAt",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(name),
                    D1Type::Integer(i32::try_from(bytes).unwrap_or(i32::MAX)),
                    ms(now),
                ],
            )?
            .first(None)
            .await?
            .ok_or_else(|| worker::Error::RustError("saving a file returned no row".into()))
    }

    /// Forgets `member`'s file `name`; whether there was one.
    pub async fn remove_file(&self, org: &str, member: &str, name: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM knowledge_files WHERE org_id = ?1 AND member_id = ?2 AND name = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(name)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
