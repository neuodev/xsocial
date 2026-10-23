//! The profiles the user never wants as leads. Each is kept in its canonical form
//! (models::leads::canonical_url), so "linkedin.com/in/Jane-Doe/" and
//! "https://eg.linkedin.com/in/jane-doe" are one entry, and match the lead they would become.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};
use crate::models::leads::canonical_url;

/// A profile on the blocklist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub id: String,
    /// The profile, canonical: "https://www.linkedin.com/in/jane-doe".
    pub linkedin_url: String,
    /// When it was blocked, in milliseconds.
    pub created_at: i64,
}

impl Blocked {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            linkedin_url: row.get("linkedin_url")?,
            created_at: row.get("created_at")?,
        })
    }
}

pub struct Blocklist<'a> {
    db: &'a Database,
}

impl<'a> Blocklist<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Every blocked profile, the latest blocked first.
    pub fn list(&self) -> rusqlite::Result<Vec<Blocked>> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM blocklist ORDER BY created_at DESC, rowid DESC")?;
        let rows = statement.query_map([], Blocked::from_row)?;
        rows.collect()
    }

    /// Blocks a profile, given in any form a link takes; one blocked already comes back as it
    /// is. `None` for anything that is not a person's LinkedIn profile.
    pub fn add(&self, url: &str) -> rusqlite::Result<Option<Blocked>> {
        let Some(linkedin_url) = canonical_url(url) else {
            return Ok(None);
        };
        self.db
            .connection()
            .query_row(
                "INSERT INTO blocklist (id, linkedin_url, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (linkedin_url) DO UPDATE SET linkedin_url = excluded.linkedin_url
                 RETURNING *",
                params![new_id(), linkedin_url, now()],
                Blocked::from_row,
            )
            .map(Some)
    }

    /// Takes a profile, in any form, off the blocklist; false when it was not on it.
    pub fn remove(&self, url: &str) -> rusqlite::Result<bool> {
        let Some(linkedin_url) = canonical_url(url) else {
            return Ok(false);
        };
        let removed = self.db.connection().execute(
            "DELETE FROM blocklist WHERE linkedin_url = ?1",
            [linkedin_url],
        )?;
        Ok(removed == 1)
    }

    /// Whether a profile, in any form, is blocked; false for anything that is not a profile.
    pub fn contains(&self, url: &str) -> rusqlite::Result<bool> {
        let Some(linkedin_url) = canonical_url(url) else {
            return Ok(false);
        };
        self.db
            .connection()
            .query_row(
                "SELECT 1 FROM blocklist WHERE linkedin_url = ?1",
                [linkedin_url],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;

    #[test]
    fn blocks_a_profile_once_however_it_is_written() {
        let db = Database::open_in_memory().unwrap();

        let first = db
            .blocklist()
            .add("linkedin.com/in/Jane-Doe/")
            .unwrap()
            .unwrap();
        let again = db
            .blocklist()
            .add("https://eg.linkedin.com/in/jane-doe?trk=x")
            .unwrap()
            .unwrap();

        assert_eq!(first.linkedin_url, "https://www.linkedin.com/in/jane-doe");
        assert_eq!(again.id, first.id);
        assert_eq!(db.blocklist().list().unwrap(), [first]);
        assert!(
            db.blocklist()
                .contains("www.linkedin.com/in/jane-doe")
                .unwrap()
        );
        assert_eq!(
            db.blocklist()
                .add("https://www.linkedin.com/company/acme")
                .unwrap(),
            None
        );
    }

    #[test]
    fn unblocks_a_profile() {
        let db = Database::open_in_memory().unwrap();
        db.blocklist().add("linkedin.com/in/jane").unwrap();

        assert!(
            db.blocklist()
                .remove("https://www.linkedin.com/in/jane/")
                .unwrap()
        );
        assert!(!db.blocklist().remove("linkedin.com/in/jane").unwrap());
        assert!(!db.blocklist().contains("linkedin.com/in/jane").unwrap());
        assert!(db.blocklist().list().unwrap().is_empty());
    }
}
