//! What was done on LinkedIn on a lead's post or comment: a reaction, a repost or a comment (a
//! reply is a comment too), each an [`Engagement`], whoever made it ([`Source`]). The schema, and
//! how engagements relate to proposals and schedules, is migrations/0036_schedules.sql.
//!
//! An engagement is a fact about LinkedIn, so it is tied to the activity it is on, not to a
//! proposal: the Chrome extension only knows which post the user liked. Taking a reaction back
//! keeps it, marked undone ([`Engagements::undo_reaction`]).

use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};
use crate::models::proposals::{Part, Reaction};
use crate::models::schedules;

// What an engagement is, where the app learned of it, and the rules engagements are told apart
// by, shared with the API (packages/core).
pub use xsocial_core::engagements::{
    ByHand, Content, Known, Recorded, Source, comment_id_of, fuller, known_comment, post_id_of,
    same_comment, same_words,
};

/// An engagement's content read back from a row's `part`, `reaction` and `text` columns, which
/// the table's CHECKs keep in step: a reaction always has its `reaction`, a comment its `text`.
pub(crate) fn content_from_row(row: &Row) -> rusqlite::Result<Content> {
    let part: Part = row.get("part")?;
    let content = Content::from_columns(part, row.get("reaction")?, row.get("text")?);
    content.ok_or(rusqlite::Error::InvalidQuery)
}

/// One thing done on LinkedIn, as stored. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "activityId": "…", "part": "reaction", "reaction": "like",
///   "linkedinUrn": null, "source": "extension", "madeAt": 1791000000000, "undoneAt": null,
///   "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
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
            content: content_from_row(row)?,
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

    /// Records what was done, as [`record`] does; `None` when it was recorded already. The app
    /// records through the schedules it sends and [`Self::record_by_hand`]; only the tests record
    /// an engagement alone.
    #[cfg(test)]
    pub fn record(&self, made: &Made) -> rusqlite::Result<Option<Engagement>> {
        record(&self.db.connection(), made)
    }

    /// Records what the user made by hand on an activity at `at`, told by `source` (the
    /// extension, Claude, or the user themselves), and cancels the schedule of that part still
    /// waiting for it, so the app never makes it twice; in one transaction. An unreaction takes
    /// the standing reaction back instead. True when it changed something: false for what was
    /// recorded already (the reaction standing, the repost, a comment as the same URN), or an
    /// unreaction with none standing.
    ///
    /// | made by hand | waiting before       | after                                  |
    /// | ------------ | -------------------- | -------------------------------------- |
    /// | like         | like due at 10:14    | the like recorded, the schedule cancelled |
    /// | comment      | nothing              | the comment recorded                   |
    /// | unreaction   | like standing        | the like marked undone                 |
    pub fn record_by_hand(
        &self,
        activity_id: &str,
        made: &ByHand,
        source: Source,
        at: i64,
    ) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let Some((content, linkedin_urn)) = made.engagement() else {
            let undone = undo_reaction(&transaction, activity_id, at)?;
            transaction.commit()?;
            return Ok(undone);
        };
        let part = content.part();
        let made = Made {
            activity_id: activity_id.to_string(),
            content,
            linkedin_urn,
            source,
            made_at: at,
        };
        let recorded = record(&transaction, &made)?;
        schedules::cancel_waiting(&transaction, activity_id, part)?;
        transaction.commit()?;
        Ok(recorded.is_some())
    }

    /// The engagement with this id; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Engagement>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM engagements WHERE id = ?1",
                [id],
                Engagement::from_row,
            )
            .optional()
    }

    /// Everything done on an activity, the earliest first, undone reactions included.
    pub fn for_activity(&self, activity_id: &str) -> rusqlite::Result<Vec<Engagement>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM engagements WHERE activity_id = ?1 ORDER BY made_at, rowid")?;
        let rows = statement.query_map([activity_id], Engagement::from_row)?;
        rows.collect()
    }

    /// The comments recorded as this comment on LinkedIn, by its id ([`comment_id_of`]), on
    /// whichever lead activities it was made on: none when no recorded comment has its URN.
    ///
    ///   "7516610787713548288" → the comment recorded as
    ///     urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)
    pub fn comments_with_id(&self, comment_id: &str) -> rusqlite::Result<Vec<Engagement>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM engagements
             WHERE part = 'comment' AND linkedin_urn LIKE '%,' || ?1 || ')'
             ORDER BY made_at, rowid",
        )?;
        let rows = statement.query_map([comment_id], Engagement::from_row)?;
        let comments = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        // LIKE narrows them down; the id itself decides.
        Ok(comments
            .into_iter()
            .filter(|comment| {
                comment.linkedin_urn.as_deref().and_then(comment_id_of) == Some(comment_id)
            })
            .collect())
    }

    /// The comments recorded with no URN whose words are `text`'s, or start it (`text` cut short,
    /// as a notification shows it), the earliest first: those the extension saw made, which it
    /// could not name.
    ///
    /// | recorded, no URN                 | text                   | found |
    /// | -------------------------------- | ---------------------- | ----- |
    /// | "Well said,\nJane!"              | "Well said, Jane!"     | yes   |
    /// | "Well said, Jane! See you soon." | "Well said, Jane! Se…" | yes   |
    /// | "Well said, Jane!" as URN u      | "Well said, Jane!"     | no: named already |
    /// | "Well put"                       | "Well said, Jane!"     | no    |
    pub fn unnamed_comments(&self, text: &str) -> rusqlite::Result<Vec<Engagement>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM engagements
             WHERE part = 'comment' AND linkedin_urn IS NULL
             ORDER BY made_at, rowid",
        )?;
        let rows = statement.query_map([], Engagement::from_row)?;
        let comments = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(comments
            .into_iter()
            .filter(|comment| {
                comment
                    .content
                    .text()
                    .is_some_and(|recorded| same_words(recorded, text) || fuller(text, recorded))
            })
            .collect())
    }

    /// Names a comment recorded with no URN as the comment `urn` on LinkedIn, so it is found by
    /// it from now on; false for an unknown id, or one named already.
    pub fn name_comment(&self, id: &str, urn: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE engagements SET linkedin_urn = ?2
             WHERE id = ?1 AND part = 'comment' AND linkedin_urn IS NULL",
            params![id, urn],
        )?;
        Ok(changed == 1)
    }

    /// Gives a comment the fuller `text` of what it was recorded with, cut short ([`fuller`]);
    /// false when `text` is no fuller (the same, shorter, or other words), or for an unknown id.
    pub fn complete_comment(&self, id: &str, text: &str) -> rusqlite::Result<bool> {
        let Some(engagement) = self.get(id)? else {
            return Ok(false);
        };
        let Some(recorded) = engagement.content.text() else {
            return Ok(false);
        };
        if !fuller(recorded, text) {
            return Ok(false);
        }
        let changed = self.db.connection().execute(
            "UPDATE engagements SET text = ?2 WHERE id = ?1",
            params![id, text],
        )?;
        Ok(changed == 1)
    }

    /// Marks the reaction standing on an activity taken back at `at`, as [`undo_reaction`] does;
    /// false when none stands. The app takes one back through [`Self::record_by_hand`].
    #[cfg(test)]
    pub fn undo_reaction(&self, activity_id: &str, at: i64) -> rusqlite::Result<bool> {
        undo_reaction(&self.db.connection(), activity_id, at)
    }

    /// Deletes an engagement recorded by mistake, e.g. a comment Claude was told about that the
    /// user never posted; false for an unknown id, and for one a schedule made, which is on
    /// LinkedIn for sure.
    pub fn delete(&self, id: &str) -> rusqlite::Result<bool> {
        let deleted = self.db.connection().execute(
            "DELETE FROM engagements WHERE id = ?1 AND source <> 'schedule'",
            [id],
        )?;
        Ok(deleted == 1)
    }
}

/// Records what was done on `connection`, which may be a transaction the caller holds (as the
/// proposals do, to settle the proposal in the same one), unless it is recorded already; `None`
/// then, with nothing changed. LinkedIn keeps one reaction per person on a post, so a new one
/// takes the place of the one standing:
///
/// | made                 | already recorded       | after                                   |
/// | -------------------- | ---------------------- | --------------------------------------- |
/// | reaction like        | nothing                | like                                    |
/// | reaction like        | like, standing         | as it was: `None`                       |
/// | reaction celebrate   | like, standing         | like undone at its time, celebrate      |
/// | repost               | a repost               | as it was: `None` (a post is reposted once) |
/// | comment as URN u     | a comment as URN u     | as it was: `None` (seen twice)          |
/// | comment "Well said" as URN u | "Well said", no URN | it, now as URN u: `None`        |
/// | comment "Well said" as URN v | "Well said" as URN u | both: two comments             |
/// | comment "Well said"  | "Well said", any URN   | as it was: `None`                       |
/// | comment              | another comment        | both                                    |
///
/// Fails, recording nothing, for an activity that does not exist, and for a repost or comment
/// made through a schedule with no URN (Publora always returns one).
pub(crate) fn record(connection: &Connection, made: &Made) -> rusqlite::Result<Option<Engagement>> {
    let activity = made.activity_id.as_str();
    let known = match &made.content {
        Content::Reaction { reaction } => {
            same_or_new(standing_reaction(connection, activity)? == Some(*reaction))
        }
        Content::Repost => same_or_new(exists(
            connection,
            "SELECT 1 FROM engagements WHERE activity_id = ?1 AND part = 'repost'",
            [activity],
        )?),
        Content::Comment { text } => {
            comment_recorded(connection, activity, text, made.linkedin_urn.as_deref())?
        }
    };
    match known {
        Known::Same => return Ok(None),
        Known::Named(id) => {
            connection.execute(
                "UPDATE engagements SET linkedin_urn = ?2 WHERE id = ?1",
                params![id, made.linkedin_urn],
            )?;
            return Ok(None);
        }
        Known::Completed(id) => {
            connection.execute(
                "UPDATE engagements SET text = ?2 WHERE id = ?1",
                params![id, made.content.text()],
            )?;
            return connection
                .query_row(
                    "SELECT * FROM engagements WHERE id = ?1",
                    [id],
                    Engagement::from_row,
                )
                .map(Some);
        }
        Known::New => {}
    }
    if made.content.part() == Part::Reaction {
        undo_reaction(connection, activity, made.made_at)?;
    }
    connection
        .query_row(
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
        .map(Some)
}

/// Marks the reaction standing on an activity taken back at `at`, on `connection` (see
/// [`record`]); false when none stands.
pub(crate) fn undo_reaction(
    connection: &Connection,
    activity_id: &str,
    at: i64,
) -> rusqlite::Result<bool> {
    let changed = connection.execute(
        "UPDATE engagements SET undone_at = ?2
         WHERE activity_id = ?1 AND part = 'reaction' AND undone_at IS NULL",
        params![activity_id, at],
    )?;
    Ok(changed > 0)
}

// The reaction standing on an activity: the one not taken back, if any.
fn standing_reaction(
    connection: &Connection,
    activity_id: &str,
) -> rusqlite::Result<Option<Reaction>> {
    connection
        .query_row(
            "SELECT reaction FROM engagements
             WHERE activity_id = ?1 AND part = 'reaction' AND undone_at IS NULL",
            [activity_id],
            |row| row.get(0),
        )
        .optional()
}

// `Same` when a reaction or repost was found recorded, `New` when not.
fn same_or_new(found: bool) -> Known {
    if found { Known::Same } else { Known::New }
}

// What is recorded already of a comment on the activity (`known_comment`, shared with the API).
fn comment_recorded(
    connection: &Connection,
    activity_id: &str,
    text: &str,
    urn: Option<&str>,
) -> rusqlite::Result<Known> {
    let mut statement = connection.prepare(
        "SELECT id, text, linkedin_urn FROM engagements
         WHERE activity_id = ?1 AND part = 'comment'",
    )?;
    let comments = statement
        .query_map([activity_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let recorded: Vec<Recorded> = comments
        .iter()
        .map(|(id, text, urn)| Recorded {
            id,
            text,
            urn: urn.as_deref(),
        })
        .collect();
    Ok(known_comment(&recorded, text, urn))
}

// Whether `sql`, run with `params`, finds a row.
fn exists(connection: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<bool> {
    connection
        .query_row(sql, params, |_| Ok(()))
        .optional()
        .map(|found| found.is_some())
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

    fn comment(text: &str) -> Content {
        Content::Comment {
            text: text.to_string(),
        }
    }

    // Records `made`, which the test knows is new.
    fn recorded(db: &Database, made: &Made) -> Engagement {
        db.engagements().record(made).unwrap().unwrap()
    }

    #[test]
    fn records_each_part_and_reads_it_back_in_order() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);

        let liked = recorded(&db, &made(&post, like(), Source::Extension));
        let commented = recorded(
            &db,
            &Made {
                made_at: 6_000,
                ..made(&post, comment("Well said!"), Source::Manual)
            },
        );

        assert_eq!(liked.content, like());
        assert_eq!(commented.content, comment("Well said!"));
        assert_eq!(
            db.engagements().for_activity(&post).unwrap(),
            [liked.clone(), commented]
        );
        assert_eq!(db.engagements().get(&liked.id).unwrap(), Some(liked));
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

        for (n, source) in sources.into_iter().enumerate() {
            recorded(
                &db,
                &Made {
                    linkedin_urn: Some(format!("urn:li:comment:{n}")),
                    ..made(&post, comment("Hi"), source)
                },
            );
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

    // A comment the extension saw made, with no URN, then saw again on its post's page, with
    // one: recorded once, and given its URN. Another comment of the same words is another.
    #[test]
    fn records_a_comment_seen_made_then_on_its_page_once() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let with_urn = |text: &str, urn: &str| Made {
            linkedin_urn: Some(urn.to_string()),
            ..made(&post, comment(text), Source::Extension)
        };

        recorded(
            &db,
            &made(&post, comment("Well said,\nJane!"), Source::Extension),
        );
        let seen = db
            .engagements()
            .record(&with_urn("Well said, Jane!", "urn:li:comment:1"))
            .unwrap();
        let again = db
            .engagements()
            .record(&made(&post, comment("Well said, Jane!"), Source::Extension))
            .unwrap();
        let twice = db
            .engagements()
            .record(&with_urn("Well said, Jane!", "urn:li:comment:2"))
            .unwrap();

        assert_eq!((seen, again), (None, None));
        assert!(twice.is_some());
        let urns: Vec<Option<String>> = db
            .engagements()
            .for_activity(&post)
            .unwrap()
            .into_iter()
            .map(|engagement| engagement.linkedin_urn)
            .collect();
        assert_eq!(
            urns,
            [
                Some("urn:li:comment:1".to_string()),
                Some("urn:li:comment:2".to_string())
            ]
        );
    }

    // A comment recorded from a notification, cut short and named on its post's share, then
    // seen whole on the post's page, named on its activity: one comment, now with all its text,
    // reported as changed. Seen whole once more, nothing changes.
    #[test]
    fn completes_a_comment_seen_cut_short_then_whole() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let seen = |text: &str, urn: &str| Made {
            linkedin_urn: Some(urn.to_string()),
            ..made(&post, comment(text), Source::Extension)
        };
        recorded(
            &db,
            &seen(
                "Nice one ya Ahmed. I worked on…",
                "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
            ),
        );
        let whole = seen(
            "Nice one ya Ahmed. I worked on an EdTech product myself.",
            "urn:li:comment:(activity:7516386700000000000,7516610787713548288)",
        );

        let completed = db.engagements().record(&whole).unwrap().unwrap();
        let again = db.engagements().record(&whole).unwrap();

        assert_eq!(
            completed.content,
            comment("Nice one ya Ahmed. I worked on an EdTech product myself.")
        );
        assert_eq!(again, None);
        assert_eq!(db.engagements().for_activity(&post).unwrap(), [completed]);
    }

    // A notification names the user's comment by its id, and shows its text, perhaps cut short:
    // a comment recorded with no URN is found by its words, then named, then found by its id,
    // and its cut text is completed only by a fuller one.
    #[test]
    fn finds_a_comment_by_its_id_or_by_its_words() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let urn = "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)";
        let made_live = recorded(
            &db,
            &made(
                &post,
                comment("Well said, Jane! See you soon."),
                Source::Extension,
            ),
        );
        recorded(&db, &made(&post, comment("Well put"), Source::Extension));

        let found = db
            .engagements()
            .unnamed_comments("Well said, Jane! Se…")
            .unwrap();
        assert_eq!(found, std::slice::from_ref(&made_live));
        assert!(
            db.engagements()
                .comments_with_id("7516610787713548288")
                .unwrap()
                .is_empty()
        );

        assert!(db.engagements().name_comment(&made_live.id, urn).unwrap());
        assert!(!db.engagements().name_comment(&made_live.id, urn).unwrap());
        let named = db
            .engagements()
            .comments_with_id("7516610787713548288")
            .unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].linkedin_urn.as_deref(), Some(urn));
        assert!(
            db.engagements()
                .unnamed_comments("Well said, Jane!")
                .unwrap()
                .is_empty()
        );
        // Another comment's id, one digit longer, is not this one.
        assert!(
            db.engagements()
                .comments_with_id("516610787713548288")
                .unwrap()
                .is_empty()
        );

        assert!(
            !db.engagements()
                .complete_comment(&made_live.id, "Well said")
                .unwrap()
        );
        assert!(
            db.engagements()
                .complete_comment(&made_live.id, "Well said, Jane! See you soon. Cheers")
                .unwrap()
        );
    }

    // Publora returns the URN of a repost or comment it made, never of a reaction.
    #[test]
    fn needs_the_urn_of_a_repost_or_comment_publora_made() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);

        assert!(
            db.engagements()
                .record(&made(&post, Content::Repost, Source::Schedule))
                .is_err()
        );
        let repost = recorded(
            &db,
            &Made {
                linkedin_urn: Some("urn:li:share:1".to_string()),
                ..made(&post, Content::Repost, Source::Schedule)
            },
        );
        assert_eq!(repost.linkedin_urn.as_deref(), Some("urn:li:share:1"));
        recorded(&db, &made(&post, like(), Source::Schedule));
    }

    #[test]
    fn refuses_an_activity_that_does_not_exist() {
        let db = Database::open_in_memory().unwrap();

        assert!(
            db.engagements()
                .record(&made("nowhere", like(), Source::Extension))
                .is_err()
        );
    }

    #[test]
    fn records_a_reaction_once_and_a_new_one_in_place_of_the_one_standing() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let celebrate = Content::Reaction {
            reaction: Reaction::Celebrate,
        };
        recorded(&db, &made(&post, like(), Source::Extension));

        let again = Made {
            made_at: 6_000,
            ..made(&post, like(), Source::Extension)
        };
        assert_eq!(db.engagements().record(&again).unwrap(), None);
        recorded(
            &db,
            &Made {
                made_at: 7_000,
                ..made(&post, celebrate.clone(), Source::Extension)
            },
        );

        let all = db.engagements().for_activity(&post).unwrap();
        let reactions: Vec<(Content, Option<i64>)> = all
            .into_iter()
            .map(|engagement| (engagement.content, engagement.undone_at))
            .collect();
        assert_eq!(reactions, [(like(), Some(7_000)), (celebrate, None)]);
    }

    #[test]
    fn records_a_repost_once_and_a_comment_once_per_urn() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let seen = |urn: Option<&str>| Made {
            linkedin_urn: urn.map(str::to_string),
            ..made(&post, comment("Hi"), Source::Extension)
        };

        recorded(&db, &made(&post, Content::Repost, Source::Extension));
        assert_eq!(
            db.engagements()
                .record(&made(&post, Content::Repost, Source::Claude))
                .unwrap(),
            None
        );
        recorded(&db, &seen(Some("urn:li:comment:1")));
        assert_eq!(
            db.engagements()
                .record(&seen(Some("urn:li:comment:1")))
                .unwrap(),
            None
        );
        // A second comment, or one of other words whose URN is not known, is one more.
        recorded(&db, &seen(Some("urn:li:comment:2")));
        recorded(&db, &made(&post, comment("Hello"), Source::Extension));

        assert_eq!(db.engagements().for_activity(&post).unwrap().len(), 4);
    }

    #[test]
    fn takes_back_the_standing_reaction_and_keeps_it_marked_undone() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        recorded(&db, &made(&post, like(), Source::Extension));

        assert!(db.engagements().undo_reaction(&post, 7_000).unwrap());
        assert!(!db.engagements().undo_reaction(&post, 8_000).unwrap());

        let all = db.engagements().for_activity(&post).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].undone_at, Some(7_000));
    }

    #[test]
    fn deletes_a_mistake_but_never_what_publora_made() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let told = recorded(&db, &made(&post, comment("Hi"), Source::Claude));
        let sent = recorded(&db, &made(&post, like(), Source::Schedule));

        assert!(db.engagements().delete(&told.id).unwrap());
        assert!(!db.engagements().delete(&told.id).unwrap());
        assert!(!db.engagements().delete(&sent.id).unwrap());
        assert_eq!(db.engagements().for_activity(&post).unwrap(), [sent]);
    }

    #[test]
    fn writes_its_content_beside_its_other_fields_in_json() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let liked = recorded(&db, &made(&post, like(), Source::Extension));

        let json = serde_json::to_value(&liked).unwrap();

        assert_eq!(json["part"], "reaction");
        assert_eq!(json["reaction"], "like");
        assert_eq!(json["source"], "extension");
        assert_eq!(json["madeAt"], 5_000);
    }
}
