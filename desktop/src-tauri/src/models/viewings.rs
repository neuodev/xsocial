//! The leads who viewed the user's LinkedIn profile, one [`ProfileView`] per view, as LinkedIn's
//! "Who's viewed your profile" page shows them to the Chrome extension. The schema, and how a
//! view LinkedIn tells only about ("Viewed 3d ago") is kept, is
//! migrations/0047_profile_views.sql. (A view here is a person's look at a profile, not a SQL
//! view: those end in `_view`.)

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};

/// One view of the user's profile by a lead, as stored. In JSON:
///
/// ```json
/// { "id": "…", "leadId": "…", "viewedAt": 1791000000000, "precision": 86400000,
///   "headline": "EBU Solutions Architect & Business Analyst @ e&", "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: String,
    pub lead_id: String,
    /// About when, in milliseconds, as LinkedIn said it ("Viewed 3d ago").
    pub viewed_at: i64,
    /// How precise `viewed_at` is: the unit LinkedIn rounded to, in milliseconds (86400000 for
    /// "3d", 60000 for "48m").
    pub precision: i64,
    /// What the lead does, as the page showed it then; `None` when it showed none.
    pub headline: Option<String>,
    pub created_at: i64,
}

impl ProfileView {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            viewed_at: row.get("viewed_at")?,
            precision: row.get("precision")?,
            headline: row.get("headline")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// A view to record: by which lead, about when, how precisely, and their headline then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewed {
    pub lead_id: String,
    pub viewed_at: i64,
    pub precision: i64,
    pub headline: Option<String>,
}

pub struct Viewings<'a> {
    db: &'a Database,
}

impl<'a> Viewings<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Records a view of the user's profile by a lead, in one transaction, unless it is one
    /// recorded already: a reading of it within the precision of either is the same view, as the
    /// page shows the same views each time it is opened, each a little further back. The more
    /// precise reading of the two is kept. True when it changed something.
    ///
    /// | recorded                 | read                          | after                    | changed |
    /// | ------------------------ | ----------------------------- | ------------------------ | ------- |
    /// | nothing                  | 3d ago (a day)                | that view                | yes     |
    /// | 3d ago (a day)           | 4d ago, read a day later      | as it was                | no      |
    /// | 1d ago (a day)           | 1d ago less 40m (a minute)    | the minute's reading     | yes     |
    /// | 48m ago (a minute)       | 1d ago (a day), the same view | as it was: more precise  | no      |
    /// | 3d ago (a day)           | 1h ago (an hour)              | both: a new view         | yes     |
    ///
    /// Fails, recording nothing, for an unknown lead or a precision that is not positive.
    pub fn record(&self, viewed: &Viewed) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        // The nearest view of the lead's that this reading may be.
        let known: Option<(String, i64)> = transaction
            .query_row(
                "SELECT id, precision FROM profile_views
                 WHERE lead_id = ?1 AND abs(viewed_at - ?2) <= max(precision, ?3)
                 ORDER BY abs(viewed_at - ?2) LIMIT 1",
                params![viewed.lead_id, viewed.viewed_at, viewed.precision],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let changed = match known {
            None => {
                transaction.execute(
                    "INSERT INTO profile_views
                         (id, lead_id, viewed_at, precision, headline, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        new_id(),
                        viewed.lead_id,
                        viewed.viewed_at,
                        viewed.precision,
                        viewed.headline,
                        now(),
                    ],
                )?;
                true
            }
            Some((id, precision)) if viewed.precision < precision => {
                transaction.execute(
                    "UPDATE profile_views SET viewed_at = ?2, precision = ?3 WHERE id = ?1",
                    params![id, viewed.viewed_at, viewed.precision],
                )?;
                true
            }
            Some(_) => false,
        };
        transaction.commit()?;
        Ok(changed)
    }

    /// The lead's views of the user's profile, the latest first.
    pub fn for_lead(&self, lead_id: &str) -> rusqlite::Result<Vec<ProfileView>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM profile_views WHERE lead_id = ?1 ORDER BY viewed_at DESC, rowid DESC",
        )?;
        let rows = statement.query_map([lead_id], ProfileView::from_row)?;
        rows.collect()
    }

    /// The views of the user's profile by any lead since `since`, the latest first.
    pub fn since(&self, since: i64) -> rusqlite::Result<Vec<ProfileView>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM profile_views WHERE viewed_at >= ?1 ORDER BY viewed_at DESC, rowid DESC",
        )?;
        let rows = statement.query_map([since], ProfileView::from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60 * 1000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    // When the page was first read.
    const READ: i64 = 1_791_000_000_000;

    fn lead(db: &Database, slug: &str) -> String {
        db.leads()
            .add(&format!("linkedin.com/in/{slug}"))
            .unwrap()
            .unwrap()
            .id
    }

    fn viewed(lead_id: &str, viewed_at: i64, precision: i64) -> Viewed {
        Viewed {
            lead_id: lead_id.to_string(),
            viewed_at,
            precision,
            headline: Some("Solutions Architect".to_string()),
        }
    }

    // (when, how precisely) of each of the lead's views, the latest first.
    fn views(db: &Database, lead_id: &str) -> Vec<(i64, i64)> {
        db.viewings()
            .for_lead(lead_id)
            .unwrap()
            .iter()
            .map(|view| (view.viewed_at, view.precision))
            .collect()
    }

    #[test]
    fn records_a_view_once_as_the_page_shows_it_further_back() {
        let db = Database::open_in_memory().unwrap();
        let ziad = lead(&db, "ziad-khattab");
        let viewings = db.viewings();

        // "Viewed 3d ago", then "4d ago" a day later, then "3d ago" read an hour later.
        assert!(
            viewings
                .record(&viewed(&ziad, READ - 3 * DAY, DAY))
                .unwrap()
        );
        assert!(
            !viewings
                .record(&viewed(&ziad, READ + DAY - 4 * DAY, DAY))
                .unwrap()
        );
        assert!(
            !viewings
                .record(&viewed(&ziad, READ + HOUR - 3 * DAY, DAY))
                .unwrap()
        );

        assert_eq!(views(&db, &ziad), [(READ - 3 * DAY, DAY)]);
    }

    #[test]
    fn keeps_the_more_precise_reading_of_a_view() {
        let db = Database::open_in_memory().unwrap();
        let merna = lead(&db, "merna-mohamed");
        let viewings = db.viewings();

        // "Viewed 1d ago", then the same view as "Viewed 23h ago": an hour is more precise.
        assert!(viewings.record(&viewed(&merna, READ - DAY, DAY)).unwrap());
        assert!(
            viewings
                .record(&viewed(&merna, READ - 23 * HOUR, HOUR))
                .unwrap()
        );
        // And a day's reading of it again changes nothing.
        assert!(!viewings.record(&viewed(&merna, READ - DAY, DAY)).unwrap());

        assert_eq!(views(&db, &merna), [(READ - 23 * HOUR, HOUR)]);
    }

    #[test]
    fn records_a_later_view_and_another_leads_apart() {
        let db = Database::open_in_memory().unwrap();
        let ziad = lead(&db, "ziad-khattab");
        let dina = lead(&db, "dinasaadlashin");
        let viewings = db.viewings();

        viewings
            .record(&viewed(&ziad, READ - 3 * DAY, DAY))
            .unwrap();
        assert!(viewings.record(&viewed(&ziad, READ - HOUR, HOUR)).unwrap());
        assert!(viewings.record(&viewed(&dina, READ - HOUR, HOUR)).unwrap());

        assert_eq!(
            views(&db, &ziad),
            [(READ - HOUR, HOUR), (READ - 3 * DAY, DAY)]
        );
        assert_eq!(views(&db, &dina), [(READ - HOUR, HOUR)]);
        assert_eq!(viewings.since(READ - 2 * DAY).unwrap().len(), 2);
        assert_eq!(viewings.since(READ - 4 * DAY).unwrap().len(), 3);
    }

    #[test]
    fn records_nothing_for_an_unknown_lead_or_no_precision() {
        let db = Database::open_in_memory().unwrap();
        let ziad = lead(&db, "ziad-khattab");

        assert!(db.viewings().record(&viewed("nope", READ, DAY)).is_err());
        assert!(db.viewings().record(&viewed(&ziad, READ, 0)).is_err());
    }
}
