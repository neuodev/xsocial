//! What the app will send through Publora, and when: one [`Schedule`] per part of an approved
//! proposal (its reaction, repost or comment), each with what it sends ([`Content`]) and when it
//! is due. The schema, and how schedules relate to proposals and engagements, is
//! migrations/0036_schedules.sql.
//!
//! A schedule's life ([`Status`]):
//!
//! ```text
//!   scheduled ──> sending ──> done
//!       │            │
//!       └─> cancelled └─> failed
//! ```
//!
//! For a post approved at 10:00 with a like and a comment, two schedules:
//!
//! | part     | content                 | due   | status, once sent      |
//! | -------- | ----------------------- | ----- | ---------------------- |
//! | reaction | like                    | 10:14 | done, its engagement   |
//! | comment  | "Well said!"            | 10:31 | done, its engagement   |

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::engagements::Content;
use crate::models::text_enum;

/// Where a schedule stands; see the life drawn above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for its due time.
    Scheduled,
    /// Claimed by a sender, which only one holds, so it cannot go out twice.
    Sending,
    /// Sent, as its engagement.
    Done,
    /// Sending it failed; `error` says why.
    Failed,
    /// No longer to be sent: the user took it back, or made it by hand first.
    Cancelled,
}

text_enum!(Status {
    Scheduled => "scheduled",
    Sending => "sending",
    Done => "done",
    Failed => "failed",
    Cancelled => "cancelled",
});

/// One part of an approved proposal, to send through Publora. In JSON, its content's fields sit
/// beside the others:
///
/// ```json
/// { "id": "…", "proposalId": "…", "part": "comment", "text": "Well said!",
///   "dueAt": 1791000000000, "status": "scheduled", "engagementId": null, "error": null,
///   "createdAt": 1790999000000, "updatedAt": 1790999000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub proposal_id: String,
    #[serde(flatten)]
    pub content: Content,
    /// When it is to be sent, in milliseconds.
    pub due_at: i64,
    pub status: Status,
    /// What sending it did on LinkedIn, once done.
    pub engagement_id: Option<String>,
    /// Why sending it failed, e.g. "Publora refused the key".
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Schedule {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            proposal_id: row.get("proposal_id")?,
            content: Content::from_row(row)?,
            due_at: row.get("due_at")?,
            status: row.get("status")?,
            engagement_id: row.get("engagement_id")?,
            error: row.get("error")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

pub struct Schedules<'a> {
    db: &'a Database,
}

impl<'a> Schedules<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Schedules `content` of a proposal for `due_at`. Fails, scheduling nothing, while the same
    /// part of it is already scheduled or sending (cancel that one first), and for a proposal
    /// that does not exist.
    pub fn add(
        &self,
        proposal_id: &str,
        content: &Content,
        due_at: i64,
    ) -> rusqlite::Result<Schedule> {
        let at = now();
        self.db.connection().query_row(
            "INSERT INTO schedules (id, proposal_id, part, reaction, text, due_at, created_at,
                 updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             RETURNING *",
            params![
                new_id(),
                proposal_id,
                content.part(),
                content.reaction(),
                content.text(),
                due_at,
                at,
            ],
            Schedule::from_row,
        )
    }

    /// A proposal's schedules, the earliest made first, finished ones included.
    pub fn for_proposal(&self, proposal_id: &str) -> rusqlite::Result<Vec<Schedule>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM schedules WHERE proposal_id = ?1 ORDER BY created_at, rowid")?;
        let rows = statement.query_map([proposal_id], Schedule::from_row)?;
        rows.collect()
    }

    /// The schedule to send next: the one due earliest that is due by `now` and still waiting.
    pub fn next_due(&self, now: i64) -> rusqlite::Result<Option<Schedule>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM schedules WHERE status = 'scheduled' AND due_at <= ?1
                 ORDER BY due_at, rowid LIMIT 1",
                [now],
                Schedule::from_row,
            )
            .optional()
    }

    /// Claims a waiting schedule for sending; false when another sender claimed it first, or it
    /// was cancelled meanwhile, so the caller must not send it.
    pub fn claim(&self, id: &str) -> rusqlite::Result<bool> {
        self.change(
            id,
            "UPDATE schedules SET status = 'sending', updated_at = ?2
             WHERE id = ?1 AND status = 'scheduled'",
        )
    }

    /// Records a claimed schedule sent, as `engagement_id`; false when it was not being sent.
    pub fn done(&self, id: &str, engagement_id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE schedules SET status = 'done', engagement_id = ?2, updated_at = ?3
             WHERE id = ?1 AND status = 'sending'",
            params![id, engagement_id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Records a claimed schedule failed, with why; false when it was not being sent.
    pub fn fail(&self, id: &str, error: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE schedules SET status = 'failed', error = ?2, updated_at = ?3
             WHERE id = ?1 AND status = 'sending'",
            params![id, error, now()],
        )?;
        Ok(changed == 1)
    }

    /// Cancels a waiting schedule; false once it is being sent or finished.
    pub fn cancel(&self, id: &str) -> rusqlite::Result<bool> {
        self.change(
            id,
            "UPDATE schedules SET status = 'cancelled', updated_at = ?2
             WHERE id = ?1 AND status = 'scheduled'",
        )
    }

    /// Fails every schedule still being sent, as when the app starts: it was cut short mid-send,
    /// and may or may not be on LinkedIn, so it is not sent again. Returns how many.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE schedules
             SET status = 'failed', error = 'The app closed while sending it; check LinkedIn.',
                 updated_at = ?1
             WHERE status = 'sending'",
            [now()],
        )
    }

    // Runs an UPDATE that takes the schedule's id as ?1 and the time as ?2; true when it changed
    // the schedule, false when its WHERE no longer matched.
    fn change(&self, id: &str, sql: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(sql, params![id, now()])?;
        Ok(changed == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::engagements::{Made, Source};
    use crate::models::proposals::Reaction;
    use crate::models::proposals::fixtures::being_written;

    fn comment(text: &str) -> Content {
        Content::Comment {
            text: text.to_string(),
        }
    }

    fn like() -> Content {
        Content::Reaction {
            reaction: Reaction::Like,
        }
    }

    // The engagement a schedule's sending made, on the activity its proposal answers.
    fn engagement(db: &Database, schedule: &Schedule) -> String {
        let activity_id = db
            .proposals()
            .get(&schedule.proposal_id)
            .unwrap()
            .unwrap()
            .activity_id;
        db.engagements()
            .record(&Made {
                activity_id,
                content: schedule.content.clone(),
                linkedin_urn: Some("urn:li:comment:1".to_string()),
                source: Source::Schedule,
                made_at: 6_000,
            })
            .unwrap()
            .unwrap()
            .id
    }

    #[test]
    fn sends_the_part_due_first_once_claimed() {
        let db = Database::open_in_memory().unwrap();
        let proposal = being_written(&db);
        let later = db
            .schedules()
            .add(&proposal, &comment("Well said!"), 2_000)
            .unwrap();
        let first = db.schedules().add(&proposal, &like(), 1_000).unwrap();

        assert_eq!(db.schedules().next_due(999).unwrap(), None);
        assert_eq!(db.schedules().next_due(5_000).unwrap(), Some(first.clone()));

        assert!(db.schedules().claim(&first.id).unwrap());
        // Claimed once only: a second sender must not send it too.
        assert!(!db.schedules().claim(&first.id).unwrap());
        assert_eq!(db.schedules().next_due(5_000).unwrap(), Some(later));

        let made = engagement(&db, &first);
        assert!(db.schedules().done(&first.id, &made).unwrap());
        let sent = &db.schedules().for_proposal(&proposal).unwrap()[1];
        assert_eq!(
            (sent.status, sent.engagement_id.as_deref()),
            (Status::Done, Some(made.as_str()))
        );
    }

    #[test]
    fn keeps_one_waiting_schedule_per_part_of_a_proposal() {
        let db = Database::open_in_memory().unwrap();
        let proposal = being_written(&db);
        let first = db.schedules().add(&proposal, &like(), 1_000).unwrap();

        assert!(db.schedules().add(&proposal, &like(), 2_000).is_err());

        // Cancelled, it makes room for the part to be scheduled again.
        assert!(db.schedules().cancel(&first.id).unwrap());
        assert!(db.schedules().add(&proposal, &like(), 2_000).is_ok());
    }

    #[test]
    fn cancels_only_what_is_still_waiting() {
        let db = Database::open_in_memory().unwrap();
        let proposal = being_written(&db);
        let schedule = db.schedules().add(&proposal, &like(), 1_000).unwrap();
        db.schedules().claim(&schedule.id).unwrap();

        assert!(!db.schedules().cancel(&schedule.id).unwrap());
        assert!(
            db.schedules()
                .fail(&schedule.id, "Publora is down")
                .unwrap()
        );

        let failed = &db.schedules().for_proposal(&proposal).unwrap()[0];
        assert_eq!(failed.status, Status::Failed);
        assert_eq!(failed.error.as_deref(), Some("Publora is down"));
    }

    #[test]
    fn fails_what_was_cut_short_mid_send() {
        let db = Database::open_in_memory().unwrap();
        let proposal = being_written(&db);
        let sending = db.schedules().add(&proposal, &like(), 1_000).unwrap();
        db.schedules().claim(&sending.id).unwrap();
        db.schedules()
            .add(&proposal, &comment("Nice"), 2_000)
            .unwrap();

        assert_eq!(db.schedules().fail_interrupted().unwrap(), 1);

        let statuses: Vec<Status> = db
            .schedules()
            .for_proposal(&proposal)
            .unwrap()
            .iter()
            .map(|schedule| schedule.status)
            .collect();
        assert_eq!(statuses, [Status::Failed, Status::Scheduled]);
    }

    #[test]
    fn refuses_a_proposal_that_does_not_exist() {
        let db = Database::open_in_memory().unwrap();

        assert!(db.schedules().add("nowhere", &like(), 1_000).is_err());
    }
}
