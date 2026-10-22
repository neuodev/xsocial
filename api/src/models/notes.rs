//! What members taught Claude about engaging with a lead, each note its author's. See
//! migrations/0002_leads.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, changes, ms};

pub struct Notes<'a> {
    pub(super) db: &'a Db,
}

/// A note, as the desktop's `Note` (desktop/src-tauri/src/models/notes.rs), with its author.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub lead_id: String,
    /// The member who wrote it.
    pub member_id: String,
    pub text: String,
    pub created_at: i64,
}

const NOTE: &str = "id, lead_id AS leadId, member_id AS memberId, text, created_at AS createdAt";

impl Notes<'_> {
    /// The notes on `org`'s lead `lead`, oldest first.
    pub async fn of_lead(&self, org: &str, lead: &str) -> worker::Result<Vec<Note>> {
        self.db
            .statement(
                &format!(
                    "SELECT {NOTE} FROM notes WHERE org_id = ?1 AND lead_id = ?2
                     ORDER BY created_at, id"
                ),
                &[D1Type::Text(org), D1Type::Text(lead)],
            )?
            .all()
            .await?
            .results()
    }

    /// Writes `text` (trimmed, not blank: the caller checks) on `org`'s lead `lead` as `id`, by
    /// `member`, at `now`.
    pub async fn add(
        &self,
        org: &str,
        lead: &str,
        id: &str,
        member: &str,
        text: &str,
        now: i64,
    ) -> worker::Result<Note> {
        self.db
            .statement(
                &format!(
                    "INSERT INTO notes (id, org_id, lead_id, member_id, text, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                     RETURNING {NOTE}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(lead),
                    D1Type::Text(member),
                    D1Type::Text(text),
                    ms(now),
                ],
            )?
            .first(None)
            .await?
            .ok_or_else(|| worker::Error::RustError("adding a note returned no row".into()))
    }

    /// Rewrites `org`'s note `id` as `text` at `now`, only if `member` wrote it; `None` otherwise.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        member: &str,
        text: &str,
        now: i64,
    ) -> worker::Result<Option<Note>> {
        self.db
            .statement(
                &format!(
                    "UPDATE notes SET text = ?4, updated_at = ?5
                     WHERE org_id = ?1 AND id = ?2 AND member_id = ?3
                     RETURNING {NOTE}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(member),
                    D1Type::Text(text),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Removes `org`'s note `id`, only if `member` wrote it; whether it did.
    pub async fn remove(&self, org: &str, id: &str, member: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM notes WHERE org_id = ?1 AND id = ?2 AND member_id = ?3",
                &[D1Type::Text(org), D1Type::Text(id), D1Type::Text(member)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
