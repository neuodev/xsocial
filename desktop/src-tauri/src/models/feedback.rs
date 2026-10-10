//! What the user taught Claude about engaging with one lead, e.g. "Keep it short, she hates
//! long comments". Every proposal for that lead is written with all of it, oldest first, so a
//! later note can refine an earlier one.

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub lead_id: String,
    pub text: String,
    /// The proposal it was given about, if any.
    pub proposal_id: Option<String>,
    pub created_at: i64,
}

impl Note {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            text: row.get("text")?,
            proposal_id: row.get("proposal_id")?,
            created_at: row.get("created_at")?,
        })
    }
}

pub struct Feedback<'a> {
    db: &'a Database,
}

impl<'a> Feedback<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Remembers a note about a lead, trimmed. `None` when it is empty once trimmed: there is
    /// nothing to remember.
    pub fn add(
        &self,
        lead_id: &str,
        text: &str,
        proposal_id: Option<&str>,
    ) -> rusqlite::Result<Option<Note>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        self.db
            .connection()
            .query_row(
                "INSERT INTO feedback (id, lead_id, text, proposal_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5) RETURNING *",
                params![new_id(), lead_id, text, proposal_id, now()],
                Note::from_row,
            )
            .map(Some)
    }

    /// Everything the user taught Claude about a lead, oldest first.
    pub fn for_lead(&self, lead_id: &str) -> rusqlite::Result<Vec<Note>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM feedback WHERE lead_id = ?1 ORDER BY created_at, rowid")?;
        let rows = statement.query_map([lead_id], Note::from_row)?;
        rows.collect()
    }

    /// Forgets a note. False for an unknown id.
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self
            .db
            .connection()
            .execute("DELETE FROM feedback WHERE id = ?1", [id])?;
        Ok(changed == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_notes_per_lead_oldest_first() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let john = db.leads().add("linkedin.com/in/john").unwrap().unwrap();

        db.feedback()
            .add(&jane.id, "  Keep it short.  ", None)
            .unwrap();
        db.feedback().add(&john.id, "Be formal.", None).unwrap();
        db.feedback()
            .add(&jane.id, "Use Egyptian Arabic.", None)
            .unwrap();

        let texts: Vec<String> = db
            .feedback()
            .for_lead(&jane.id)
            .unwrap()
            .into_iter()
            .map(|note| note.text)
            .collect();
        assert_eq!(texts, ["Keep it short.", "Use Egyptian Arabic."]);
    }

    #[test]
    fn ignores_an_empty_note() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();

        assert_eq!(db.feedback().add(&jane.id, "   ", None).unwrap(), None);
        assert!(db.feedback().for_lead(&jane.id).unwrap().is_empty());
    }

    #[test]
    fn forgets_a_note() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let note = db
            .feedback()
            .add(&jane.id, "Short.", None)
            .unwrap()
            .unwrap();

        assert!(db.feedback().remove(&note.id).unwrap());
        assert!(!db.feedback().remove(&note.id).unwrap());
        assert!(db.feedback().for_lead(&jane.id).unwrap().is_empty());
    }
}
