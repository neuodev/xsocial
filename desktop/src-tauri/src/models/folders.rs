//! The folders on the user's disk the AI engine may read, for what they hold about the user:
//! notes, talks, a bio. Each is read where it is, and never written to: the AI engine only gets
//! tools that read (src/agent.rs), and the app keeps its own uploads apart (src/knowledge.rs).

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, new_id, now};

#[derive(Debug, Clone, PartialEq)]
pub struct FolderRow {
    pub id: String,
    /// Where it is, "/Users/jane/Notes/About me".
    pub path: String,
    pub created_at: i64,
}

impl FolderRow {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            path: row.get("path")?,
            created_at: row.get("created_at")?,
        })
    }
}

pub struct Folders<'a> {
    db: &'a Database,
}

impl<'a> Folders<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Every folder, in the order they were added.
    pub fn list(&self) -> rusqlite::Result<Vec<FolderRow>> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM folders ORDER BY created_at, path")?;
        statement
            .query_map([], FolderRow::from_row)?
            .collect::<rusqlite::Result<_>>()
    }

    /// Adds a folder, or returns it as it is when it was added before. Check it is a folder
    /// first (src/knowledge.rs).
    pub fn add(&self, path: &str) -> rusqlite::Result<FolderRow> {
        let connection = self.db.connection();
        let found = connection
            .query_row(
                "SELECT * FROM folders WHERE path = ?1",
                [path],
                FolderRow::from_row,
            )
            .optional()?;
        if let Some(folder) = found {
            return Ok(folder);
        }
        connection.query_row(
            "INSERT INTO folders (id, path, created_at) VALUES (?1, ?2, ?3) RETURNING *",
            params![new_id(), path, now()],
            FolderRow::from_row,
        )
    }

    /// Stops the AI engine reading a folder, which stays on the disk as it is; false for an
    /// unknown id.
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        let removed = self
            .db
            .connection()
            .execute("DELETE FROM folders WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;

    #[test]
    fn adds_a_folder_once_and_removes_it() {
        let db = Database::open_in_memory().unwrap();

        let notes = db.folders().add("/Users/jane/Notes").unwrap();
        let again = db.folders().add("/Users/jane/Notes").unwrap();
        let talks = db.folders().add("/Users/jane/Talks").unwrap();

        assert_eq!(again, notes);
        assert_eq!(db.folders().list().unwrap(), [notes.clone(), talks]);
        assert!(db.folders().remove(&notes.id).unwrap());
        assert!(!db.folders().remove(&notes.id).unwrap());
        assert_eq!(db.folders().list().unwrap().len(), 1);
    }
}
