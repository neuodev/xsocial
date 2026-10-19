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
use crate::models::text_enum;

/// One thing the user made by hand on LinkedIn on a lead's post or comment, as the Chrome
/// extension saw it, or as they or Claude said. In JSON (the window, MCP), tagged by its `part`:
///
/// ```json
/// { "part": "reaction", "reaction": "celebrate" }
/// { "part": "repost", "urn": "urn:li:share:7350000000000000000" }
/// { "part": "comment", "text": "Well said!", "urn": null }
/// { "part": "unreaction" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ByHand {
    /// Reacted to the lead's post, in place of any reaction before.
    Reaction { reaction: Reaction },
    /// Took back their reaction to the lead's post.
    Unreaction,
    /// Reposted the lead's post, as the post `urn` on LinkedIn when it was seen.
    Repost { urn: Option<String> },
    /// Commented on the lead's post, or replied to their comment, with `text`, as the comment
    /// `urn` on LinkedIn when it was seen.
    Comment { text: String, urn: Option<String> },
}

impl ByHand {
    /// What it records, as an engagement's content and URN; `None` for an unreaction, which
    /// takes a reaction back rather than recording one.
    ///
    ///   { part: "repost", urn: "urn:li:share:7" } → (Content::Repost, Some("urn:li:share:7"))
    ///   { part: "unreaction" }                    → None
    pub fn engagement(&self) -> Option<(Content, Option<String>)> {
        match self {
            Self::Reaction { reaction } => Some((
                Content::Reaction {
                    reaction: *reaction,
                },
                None,
            )),
            Self::Unreaction => None,
            Self::Repost { urn } => Some((Content::Repost, urn.clone())),
            Self::Comment { text, urn } => {
                Some((Content::Comment { text: text.clone() }, urn.clone()))
            }
        }
    }
}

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
            Known::when(standing_reaction(connection, activity)? == Some(*reaction))
        }
        Content::Repost => Known::when(exists(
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
        Known::Completed(id) => {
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

// What is recorded already of an engagement about to be recorded.
enum Known {
    // Nothing: it is recorded as new.
    New,
    // The same, as it was: nothing changes.
    Same,
    // The same comment, by this id, whose text was cut short: it now has the fuller one.
    Completed(String),
}

impl Known {
    // `Same` when it was found, `New` when not.
    fn when(found: bool) -> Self {
        if found { Self::Same } else { Self::New }
    }
}

// What is recorded already of a comment on the activity, so seeing it again adds nothing: one as
// the same comment on LinkedIn (`same_comment`), or one with the same words (`same_words`) and no
// URN to tell them apart, as when the extension recorded it as it was made, with no URN (its
// request's answer is not read), and then saw it on the post's page, with one. That one is then
// given the URN, so the next time it is found by it. Two comments of the same words, each with
// its own URN, are two. The same comment recorded with its text cut short, as a notification
// shows it, gets the fuller text (`fuller`) when seen whole, as on its post's page.
//
// | made                      | recorded                | known   |
// | ------------------------- | ----------------------- | ------- |
// | "Hi" as URN u             | "Hi" as URN u           | same    |
// | "Hi there" as URN u       | "Hi th…" as URN u       | completed: now "Hi there" |
// | "Hi" as URN u             | "Hi", no URN            | same, and it gets URN u |
// | "Hi" as URN v             | "Hi" as URN u           | new: another comment |
// | "Hi", no URN              | "Hi", any URN or none   | same    |
// | "Hi", no URN              | "Hello"                 | new     |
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
    if let Some(urn) = urn {
        let same = comments.iter().find(|(_, _, known)| {
            known
                .as_deref()
                .is_some_and(|known| same_comment(known, urn))
        });
        if let Some((id, recorded, _)) = same {
            if !fuller(recorded, text) {
                return Ok(Known::Same);
            }
            connection.execute(
                "UPDATE engagements SET text = ?2 WHERE id = ?1",
                params![id, text],
            )?;
            return Ok(Known::Completed(id.clone()));
        }
    }
    // With a URN, only one recorded without any can be it; without one, any of the same words.
    let Some((id, _, _)) = comments.into_iter().find(|(_, recorded, known)| {
        same_words(recorded, text) && (urn.is_none() || known.is_none())
    }) else {
        return Ok(Known::New);
    };
    if let Some(urn) = urn {
        connection.execute(
            "UPDATE engagements SET linkedin_urn = ?2 WHERE id = ?1",
            params![id, urn],
        )?;
    }
    Ok(Known::Same)
}

/// The id of the comment a comment's URN names, after the post it is on; `None` for a URN of
/// any other form.
///
/// | urn                                                   | id                    |
/// | ----------------------------------------------------- | --------------------- |
/// | `urn:li:comment:(activity:7514376744083030019,7514490210546499584)` | `7514490210546499584` |
/// | `urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)`  | `7516610787713548288` |
/// | `urn:li:comment:7516610787713548288`, `urn:li:share:7` | `None`               |
pub fn comment_id_of(urn: &str) -> Option<&str> {
    comment_urn_ids(urn).map(|(_, comment)| comment)
}

/// The id of the post a comment's URN names it on, by its activity or by its share, as
/// [`Activities::with_linkedin_id`](crate::models::activities::Activities::with_linkedin_id)
/// finds a post; `None` for a URN of any other form.
///
/// | urn                                                   | post id               |
/// | ----------------------------------------------------- | --------------------- |
/// | `urn:li:comment:(activity:7514376744083030019,7514490210546499584)` | `7514376744083030019` |
/// | `urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)`  | `7516386688269733891` |
/// | `urn:li:comment:7516610787713548288`, `urn:li:share:7` | `None`               |
pub fn post_id_of(urn: &str) -> Option<&str> {
    comment_urn_ids(urn).map(|(post, _)| post)
}

// The post's and the comment's ids a comment's URN holds, both all digits. The post is named
// by its kind, or by its own whole URN, as LinkedIn's requests name it when the user comments
// (extension/src/engaged.ts):
//
//   `urn:li:comment:(ugcPost:7516,7517)`        → ("7516", "7517")
//   `urn:li:comment:(urn:li:ugcPost:7516,7517)` → ("7516", "7517")
fn comment_urn_ids(urn: &str) -> Option<(&str, &str)> {
    let inner = urn.strip_prefix("urn:li:comment:(")?.strip_suffix(')')?;
    let (post, comment) = inner.split_once(',')?;
    let (_, post) = post.rsplit_once(':')?;
    let digits = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    (digits(post) && digits(comment)).then_some((post, comment))
}

// Whether two URNs name the same comment: by the comment's own id when both carry one, as
// LinkedIn names the post a comment is on by its activity in one place and by its share in
// another; else by the whole URN.
//
// | a                              | b                              | same |
// | ------------------------------ | ------------------------------ | ---- |
// | `…(activity:7517479559219392512,7517924698068791296)` | `…(ugcPost:7517479500000000000,7517924698068791296)` | yes |
// | `…(activity:7517,7518)`        | `…(activity:7517,7519)`        | no   |
// | `urn:li:comment:1`             | `urn:li:comment:1`             | yes  |
pub(crate) fn same_comment(a: &str, b: &str) -> bool {
    match (comment_id_of(a), comment_id_of(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// Whether `seen` is the fuller text of what was recorded as `recorded`, cut short where a
/// notification shows it: the words of `recorded`, its trailing "…" or "..." dropped, start
/// `seen`, the last of them perhaps cut in the middle, and `seen` says more. Spacing and line
/// breaks do not count, as in `same_words`.
///
/// | recorded                    | seen                              | fuller |
/// | --------------------------- | --------------------------------- | ------ |
/// | "I worked on…"              | "I worked on an EdTech product"   | yes    |
/// | "I worked on an Ed…"        | "I worked on an EdTech product"   | yes    |
/// | "I worked on"               | "I worked on an EdTech product"   | yes    |
/// | "I worked on an EdTech product" | "I worked on an EdTech product" | no: the same |
/// | "I worked on an EdTech product" | "I worked on"                 | no: shorter  |
/// | "I worked at…"              | "I worked on an EdTech product"   | no: other words |
/// | "…"                         | anything                          | no: nothing to go by |
pub(crate) fn fuller(recorded: &str, seen: &str) -> bool {
    if same_words(recorded, seen) {
        return false;
    }
    let cut = recorded.trim_end().trim_end_matches(['…', '.']);
    let recorded_words: Vec<&str> = cut.split_whitespace().collect();
    let seen_words: Vec<&str> = seen.split_whitespace().collect();
    let Some((last, before)) = recorded_words.split_last() else {
        return false;
    };
    if seen_words.len() < recorded_words.len() {
        return false;
    }
    let says_more =
        seen_words.len() > recorded_words.len() || seen_words[before.len()].len() > last.len();
    seen_words[..before.len()] == *before && seen_words[before.len()].starts_with(last) && says_more
}

// Whether two texts say the same, whatever their spacing and line breaks: a comment's text as
// its request sent it and as its post's page shows it may break lines differently.
//
// | a                     | b                    | same |
// | --------------------- | -------------------- | ---- |
// | "Well said, Jane!"    | "Well said,  Jane!\n" | yes  |
// | "Line one\nLine two"  | "Line one Line two"  | yes  |
// | "Well said"           | "Well put"           | no   |
pub(crate) fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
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

    #[test]
    fn reads_a_comments_and_its_posts_ids_from_its_urn() {
        // (urn, its post's id, its comment's id)
        let cases = [
            (
                "urn:li:comment:(activity:7514376744083030019,7514490210546499584)",
                Some("7514376744083030019"),
                Some("7514490210546499584"),
            ),
            (
                "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
                Some("7516386688269733891"),
                Some("7516610787713548288"),
            ),
            // As LinkedIn's requests name the post when the user comments.
            (
                "urn:li:comment:(urn:li:ugcPost:7514313023847759873,7516091022758760448)",
                Some("7514313023847759873"),
                Some("7516091022758760448"),
            ),
            ("urn:li:comment:7516610787713548288", None, None),
            ("urn:li:comment:(activity:7514,)", None, None),
            ("urn:li:comment:(7514,7515)", None, None),
            ("urn:li:comment:(activity:,7515)", None, None),
            ("urn:li:share:7", None, None),
        ];
        for (urn, post, comment) in cases {
            assert_eq!(
                (post_id_of(urn), comment_id_of(urn)),
                (post, comment),
                "{urn}"
            );
        }
    }

    #[test]
    fn tells_a_fuller_text_of_one_cut_short() {
        let full = "I worked on an EdTech product";
        let cases = [
            ("I worked on…", full, true),
            ("I worked on an Ed…", full, true),
            ("I worked on", full, true),
            ("I worked on an\nEdTech...", full, true),
            (full, full, false),
            ("Hi.", "Hi.", false),
            (full, "I worked on", false),
            ("I worked at…", full, false),
            ("…", full, false),
        ];
        for (recorded, seen, expected) in cases {
            assert_eq!(fuller(recorded, seen), expected, "{recorded:?} / {seen:?}");
        }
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
