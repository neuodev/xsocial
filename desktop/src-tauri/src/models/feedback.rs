//! What the user taught Claude about engaging with one lead, e.g. "Keep it short, she hates
//! long comments". It is about the lead, never one proposal: every proposal for that lead is
//! written with all of it, oldest first, so a later note can refine an earlier one.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub lead_id: String,
    pub text: String,
    pub created_at: i64,
}

impl Note {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            text: row.get("text")?,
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
    pub fn add(&self, lead_id: &str, text: &str) -> rusqlite::Result<Option<Note>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        self.db
            .connection()
            .query_row(
                "INSERT INTO feedback (id, lead_id, text, created_at)
                 VALUES (?1, ?2, ?3, ?4) RETURNING *",
                params![new_id(), lead_id, text, now()],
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

    /// Rewrites a note, trimmed. `None` for an unknown id, or a text empty once trimmed (to
    /// forget a note, remove it).
    pub fn update(&self, id: &str, text: &str) -> rusqlite::Result<Option<Note>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        self.db
            .connection()
            .query_row(
                "UPDATE feedback SET text = ?2 WHERE id = ?1 RETURNING *",
                params![id, text],
                Note::from_row,
            )
            .optional()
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

        db.feedback().add(&jane.id, "  Keep it short.  ").unwrap();
        db.feedback().add(&john.id, "Be formal.").unwrap();
        db.feedback().add(&jane.id, "Use Egyptian Arabic.").unwrap();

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

        assert_eq!(db.feedback().add(&jane.id, "   ").unwrap(), None);
        assert!(db.feedback().for_lead(&jane.id).unwrap().is_empty());
    }

    #[test]
    fn rewrites_a_note_keeping_its_place() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let first = db.feedback().add(&jane.id, "Short.").unwrap().unwrap();
        db.feedback().add(&jane.id, "Formal.").unwrap();

        let rewritten = db
            .feedback()
            .update(&first.id, "  Two lines at most. ")
            .unwrap();

        assert_eq!(
            rewritten.map(|note| note.text).as_deref(),
            Some("Two lines at most.")
        );
        let texts: Vec<String> = db
            .feedback()
            .for_lead(&jane.id)
            .unwrap()
            .into_iter()
            .map(|note| note.text)
            .collect();
        assert_eq!(texts, ["Two lines at most.", "Formal."]);
        assert_eq!(db.feedback().update(&first.id, "  ").unwrap(), None);
        assert_eq!(db.feedback().update("nope", "Hi").unwrap(), None);
    }

    #[test]
    fn forgets_a_note() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let note = db.feedback().add(&jane.id, "Short.").unwrap().unwrap();

        assert!(db.feedback().remove(&note.id).unwrap());
        assert!(!db.feedback().remove(&note.id).unwrap());
        assert!(db.feedback().for_lead(&jane.id).unwrap().is_empty());
    }
}
