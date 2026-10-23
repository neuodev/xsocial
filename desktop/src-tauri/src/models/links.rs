//! The links the user gave the AI engine to know them by: their website, an interview, a talk's
//! page. Each is fetched once and saved as a file in the links folder (src/knowledge.rs), which
//! the AI engine searches like the files they uploaded; the row says where the page came from
//! and when it was saved.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, now};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub url: String,
    /// The page's own title, "About | Jane Doe"; `None` when it has none.
    pub title: Option<String>,
    /// The saved page's file name in the links folder: "<id>.md", or "<id>.pdf" for a PDF.
    pub file: String,
    pub fetched_at: i64,
    pub created_at: i64,
}

impl Link {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            url: row.get("url")?,
            title: row.get("title")?,
            file: row.get("file")?,
            fetched_at: row.get("fetched_at")?,
            created_at: row.get("created_at")?,
        })
    }
}

pub struct Links<'a> {
    db: &'a Database,
}

impl<'a> Links<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Every link, oldest first.
    pub fn list(&self) -> rusqlite::Result<Vec<Link>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare("SELECT * FROM links ORDER BY created_at, id")?;
        statement
            .query_map([], Link::from_row)?
            .collect::<rusqlite::Result<_>>()
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Link>> {
        self.db
            .connection()
            .query_row("SELECT * FROM links WHERE id = ?1", [id], Link::from_row)
            .optional()
    }

    pub fn find(&self, url: &str) -> rusqlite::Result<Option<Link>> {
        self.db
            .connection()
            .query_row("SELECT * FROM links WHERE url = ?1", [url], Link::from_row)
            .optional()
    }

    /// Records a page just saved as `file`, under the id its file is named after. A link already
    /// recorded (refreshed) keeps its id and when it was added; its title, file and fetch time
    /// are the new page's.
    pub fn save(
        &self,
        id: &str,
        url: &str,
        title: Option<&str>,
        file: &str,
    ) -> rusqlite::Result<Link> {
        let at = now();
        self.db.connection().query_row(
            "INSERT INTO links (id, url, title, file, fetched_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT (id) DO UPDATE SET
                title = excluded.title, file = excluded.file, fetched_at = excluded.fetched_at
             RETURNING *",
            params![id, url, title, file, at],
            Link::from_row,
        )
    }

    /// Forgets a link; false when there was none with this id. Its file is removed by the caller.
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        let removed = self
            .db
            .connection()
            .execute("DELETE FROM links WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;

    #[test]
    fn saves_a_link_then_refreshes_it_in_place() {
        let db = Database::open_in_memory().unwrap();
        let url = "https://jane.example/about";

        let saved = db.links().save("l1", url, Some("About"), "l1.md").unwrap();
        let refreshed = db.links().save("l1", url, None, "l1.pdf").unwrap();

        assert_eq!(db.links().list().unwrap(), std::slice::from_ref(&refreshed));
        assert_eq!(refreshed.created_at, saved.created_at);
        assert_eq!(refreshed.title, None);
        assert_eq!(refreshed.file, "l1.pdf");
        assert_eq!(db.links().find(url).unwrap(), Some(refreshed));
    }

    #[test]
    fn removes_a_link() {
        let db = Database::open_in_memory().unwrap();
        db.links()
            .save("l1", "https://jane.example", None, "l1.md")
            .unwrap();

        assert!(db.links().remove("l1").unwrap());
        assert!(!db.links().remove("l1").unwrap());
        assert_eq!(db.links().get("l1").unwrap(), None);
    }
}
