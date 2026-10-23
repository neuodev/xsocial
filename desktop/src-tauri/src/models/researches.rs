//! The research the agent ran on LinkedIn profiles (src/research.rs): what each asked for and
//! what Apify charged, for the usage chart (src/budget.rs). What a research fetched is handed to
//! the agent and never stored.

use rusqlite::{Row, params};
use serde::Deserialize;

use crate::db::{Database, new_id, now};

/// One research, as kept.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Research {
    /// "https://www.linkedin.com/in/jane-doe".
    pub profile_url: String,
    /// Whether it asked for the profile's details.
    pub details: bool,
    /// At most how many posts and comments it asked for; 0 for none.
    pub posts: u32,
    pub comments: u32,
    /// The items Apify returned (and billed) across its actor runs.
    pub returned: u32,
    /// What Apify charged across them, in US dollars; `None` when it said nothing for any.
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}

impl Research {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            profile_url: row.get("profile_url")?,
            details: row.get("details")?,
            posts: row.get("posts")?,
            comments: row.get("comments")?,
            returned: row.get("returned")?,
            cost_usd: row.get("cost_usd")?,
            created_at: row.get("created_at")?,
        })
    }
}

pub struct Researches<'a> {
    db: &'a Database,
}

impl<'a> Researches<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Records a research as it ended, dated now; `created_at` is ignored.
    pub fn add(&self, research: &Research) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "INSERT INTO researches
                (id, profile_url, details, posts, comments, returned, cost_usd, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                new_id(),
                research.profile_url,
                research.details,
                research.posts,
                research.comments,
                research.returned,
                research.cost_usd,
                now()
            ],
        )?;
        Ok(())
    }

    /// The research run at `since` (milliseconds) or later, oldest first.
    pub fn since(&self, since: i64) -> rusqlite::Result<Vec<Research>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM researches WHERE created_at >= ?1 ORDER BY created_at, rowid",
        )?;
        let rows = statement.query_map([since], Research::from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_research_and_reads_the_latest() {
        let db = Database::open_in_memory().unwrap();
        let research = Research {
            profile_url: "https://www.linkedin.com/in/jane-doe".to_string(),
            details: true,
            posts: 10,
            comments: 0,
            returned: 7,
            cost_usd: Some(0.018),
            created_at: 0,
        };

        db.researches().add(&research).unwrap();

        let kept = db.researches().since(0).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].profile_url, research.profile_url);
        assert_eq!(
            (kept[0].details, kept[0].posts, kept[0].returned),
            (true, 10, 7)
        );
        assert!(kept[0].created_at > 0);
        assert!(db.researches().since(i64::MAX).unwrap().is_empty());
    }
}
