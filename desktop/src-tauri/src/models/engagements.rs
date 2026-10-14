//! What was done on LinkedIn on a lead's post or comment: a reaction, a repost or a comment (a
//! reply is a comment too), each an [`Engagement`], whoever made it ([`Source`]). The schema, and
//! how engagements relate to proposals and schedules, is migrations/0036_schedules.sql.
//!
//! An engagement is a fact about LinkedIn, so it is tied to the activity it is on, not to a
//! proposal: the Chrome extension only knows which post the user liked. Taking a reaction back
//! keeps it, marked undone ([`Engagements::undo_reaction`]).

use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::proposals::{Part, Reaction};
use crate::models::text_enum;

/// Where the app learned of an engagement: it made it, or the user did and something told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Made by the app, through Publora, as one of its schedules (models::schedules).
    Schedule,
    /// Made by the user on LinkedIn, as the Chrome extension saw it in LinkedIn's own requests.
    Extension,
    /// Made by the user on LinkedIn, as Claude recorded it through MCP (`record_by_hand`).
    Claude,
    /// Made by the user on LinkedIn, as they marked it done themselves in the window or panel.
    Manual,
}

text_enum!(Source {
    Schedule => "schedule",
    Extension => "extension",
    Claude => "claude",
    Manual => "manual",
});

/// What an engagement is, with what it carries; what a schedule sends, too. In JSON, tagged by its
/// part:
///
/// ```json
/// { "part": "reaction", "reaction": "like" }
/// { "part": "repost" }
/// { "part": "comment", "text": "Well said!" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum Content {
    Reaction { reaction: Reaction },
    Repost,
    Comment { text: String },
}

impl Content {
    /// Which part it is: `Content::Repost` → `Part::Repost`.
    pub fn part(&self) -> Part {
        match self {
            Self::Reaction { .. } => Part::Reaction,
            Self::Repost => Part::Repost,
            Self::Comment { .. } => Part::Comment,
        }
    }

    /// Its reaction, stored in the `reaction` column; `None` but for a reaction.
    pub(crate) fn reaction(&self) -> Option<Reaction> {
        match self {
            Self::Reaction { reaction } => Some(*reaction),
            Self::Repost | Self::Comment { .. } => None,
        }
    }

    /// Its text, stored in the `text` column; `None` but for a comment.
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Comment { text } => Some(text),
            Self::Reaction { .. } | Self::Repost => None,
        }
    }

    /// Read back from a row's `part`, `reaction` and `text` columns, which the table's CHECKs keep
    /// in step: a reaction always has its `reaction`, a comment its `text`.
    pub(crate) fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let part: Part = row.get("part")?;
        Ok(match part {
            Part::Reaction => Self::Reaction {
                reaction: row.get("reaction")?,
            },
            Part::Repost => Self::Repost,
            Part::Comment => Self::Comment {
                text: row.get("text")?,
            },
        })
    }
}

/// One thing done on LinkedIn, as stored. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "activityId": "…", "part": "reaction", "reaction": "like",
///   "linkedinUrn": null, "source": "extension", "madeAt": 1791000000000, "undoneAt": null,
///   "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Engagement {
    pub id: String,
    /// The lead's post or comment it is on.
    pub activity_id: String,
    #[serde(flatten)]
    pub content: Content,
    /// The post or comment it made on LinkedIn, when known (always through Publora).
    pub linkedin_urn: Option<String>,
    pub source: Source,
    /// When it was done on LinkedIn, in milliseconds.
    pub made_at: i64,
    /// When a reaction was taken back on LinkedIn; `None` while it stands, and for anything else.
    pub undone_at: Option<i64>,
    pub created_at: i64,
}

impl Engagement {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            activity_id: row.get("activity_id")?,
            content: Content::from_row(row)?,
            linkedin_urn: row.get("linkedin_urn")?,
            source: row.get("source")?,
            made_at: row.get("made_at")?,
            undone_at: row.get("undone_at")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// An engagement to record: what was done, on which activity, by whom and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub activity_id: String,
    pub content: Content,
    pub linkedin_urn: Option<String>,
    pub source: Source,
    pub made_at: i64,
}

pub struct Engagements<'a> {
    db: &'a Database,
}

impl<'a> Engagements<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Records what was done. Fails, recording nothing, for an activity that does not exist, and
    /// for one made through a schedule with no URN (Publora always returns one).
    pub fn add(&self, made: &Made) -> rusqlite::Result<Engagement> {
        self.db.connection().query_row(
            "INSERT INTO engagements (id, activity_id, part, reaction, text, linkedin_urn, source,
                 made_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             RETURNING *",
            params![
                new_id(),
                made.activity_id,
                made.content.part(),
                made.content.reaction(),
                made.content.text(),
                made.linkedin_urn,
                made.source,
                made.made_at,
                now(),
            ],
            Engagement::from_row,
        )
    }

    /// Everything done on an activity, the earliest first, undone reactions included.
    pub fn for_activity(&self, activity_id: &str) -> rusqlite::Result<Vec<Engagement>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM engagements WHERE activity_id = ?1 ORDER BY made_at, rowid")?;
        let rows = statement.query_map([activity_id], Engagement::from_row)?;
        rows.collect()
    }

    /// Marks the reaction standing on an activity taken back at `at`; false when none stands.
    pub fn undo_reaction(&self, activity_id: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE engagements SET undone_at = ?2
             WHERE activity_id = ?1 AND part = 'reaction' AND undone_at IS NULL",
            params![activity_id, at],
        )?;
        Ok(changed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::fixtures::with_post;

    fn made(activity_id: &str, content: Content, source: Source) -> Made {
        Made {
            activity_id: activity_id.to_string(),
            content,
            linkedin_urn: None,
            source,
            made_at: 5_000,
        }
    }

    fn like() -> Content {
        Content::Reaction {
            reaction: Reaction::Like,
        }
    }

    #[test]
    fn records_each_part_and_reads_it_back_in_order() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let comment = Content::Comment {
            text: "Well said!".to_string(),
        };

        let liked = db
            .engagements()
            .add(&made(&post, like(), Source::Extension))
            .unwrap();
        let commented = db
            .engagements()
            .add(&Made {
                made_at: 6_000,
                ..made(&post, comment.clone(), Source::Manual)
            })
            .unwrap();

        assert_eq!(liked.content, like());
        assert_eq!(commented.content, comment);
        assert_eq!(
            db.engagements().for_activity(&post).unwrap(),
            [liked, commented]
        );
    }

    // Every source the enum names, the table's CHECK allows too.
    #[test]
    fn stores_and_reads_back_every_source() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let sources = [
            Source::Schedule,
            Source::Extension,
            Source::Claude,
            Source::Manual,
        ];

        for source in sources {
            db.engagements()
                .add(&Made {
                    linkedin_urn: Some("urn:li:share:1".to_string()),
                    ..made(&post, Content::Repost, source)
                })
                .unwrap();
        }

        let stored: Vec<Source> = db
            .engagements()
            .for_activity(&post)
            .unwrap()
            .iter()
            .map(|engagement| engagement.source)
            .collect();
        assert_eq!(stored, sources);
    }

    #[test]
    fn needs_the_urn_of_what_publora_made() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);

        assert!(
            db.engagements()
                .add(&made(&post, Content::Repost, Source::Schedule))
                .is_err()
        );
        let repost = db
            .engagements()
            .add(&Made {
                linkedin_urn: Some("urn:li:share:1".to_string()),
                ..made(&post, Content::Repost, Source::Schedule)
            })
            .unwrap();
        assert_eq!(repost.linkedin_urn.as_deref(), Some("urn:li:share:1"));
    }

    #[test]
    fn refuses_an_activity_that_does_not_exist() {
        let db = Database::open_in_memory().unwrap();

        assert!(
            db.engagements()
                .add(&made("nowhere", like(), Source::Extension))
                .is_err()
        );
    }

    #[test]
    fn takes_back_the_standing_reaction_and_keeps_it_marked_undone() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        db.engagements()
            .add(&made(&post, like(), Source::Extension))
            .unwrap();

        assert!(db.engagements().undo_reaction(&post, 7_000).unwrap());
        assert!(!db.engagements().undo_reaction(&post, 8_000).unwrap());

        let all = db.engagements().for_activity(&post).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].undone_at, Some(7_000));
    }

    #[test]
    fn writes_its_content_beside_its_other_fields_in_json() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let liked = db
            .engagements()
            .add(&made(&post, like(), Source::Extension))
            .unwrap();

        let json = serde_json::to_value(&liked).unwrap();

        assert_eq!(json["part"], "reaction");
        assert_eq!(json["reaction"], "like");
        assert_eq!(json["source"], "extension");
        assert_eq!(json["madeAt"], 5_000);
    }
}
