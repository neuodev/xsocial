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

use rusqlite::{Connection, OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};
use crate::models::engagements::Content;
use crate::models::proposals::{Part, Reaction};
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

    /// Schedules `content` of a proposal for `due_at`, as [`schedule`] does, and returns it.
    /// Fails while the same part of it is waiting or sending, and for a proposal that does not
    /// exist. Only the tests schedule a part alone: the app schedules through its proposals.
    #[cfg(test)]
    pub fn add(
        &self,
        proposal_id: &str,
        content: &Content,
        due_at: i64,
    ) -> rusqlite::Result<Schedule> {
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
                now(),
            ],
            Schedule::from_row,
        )
    }

    /// Schedules each of `parts` of a proposal, what it sends at its time, in one transaction,
    /// as [`schedule`] does: a part already waiting or being sent keeps its own. Returns the
    /// parts it scheduled, in order.
    ///
    /// | parts                         | already waiting   | scheduled            |
    /// | ----------------------------- | ----------------- | -------------------- |
    /// | like at 10:14, comment 10:31  | nothing           | like, comment        |
    /// | like at 10:14, comment 10:31  | like at 10:05     | comment              |
    pub fn add_all(
        &self,
        proposal_id: &str,
        parts: &[(Content, i64)],
    ) -> rusqlite::Result<Vec<Part>> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let mut scheduled = Vec::new();
        for (content, at) in parts {
            if schedule(&transaction, proposal_id, content, *at)? {
                scheduled.push(content.part());
            }
        }
        transaction.commit()?;
        Ok(scheduled)
    }

    /// A proposal's schedules, the earliest made first, finished ones included.
    pub fn for_proposal(&self, proposal_id: &str) -> rusqlite::Result<Vec<Schedule>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM schedules WHERE proposal_id = ?1 ORDER BY created_at, rowid")?;
        let rows = statement.query_map([proposal_id], Schedule::from_row)?;
        rows.collect()
    }

    /// The schedule with this id; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Schedule>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM schedules WHERE id = ?1",
                [id],
                Schedule::from_row,
            )
            .optional()
    }

    /// The schedules in any of `statuses`, those still to go out (scheduled or sending) soonest
    /// due first, the others latest changed first; none for no statuses.
    ///
    /// | statuses             | order                                  |
    /// | -------------------- | -------------------------------------- |
    /// | scheduled, sending   | due 10:14, then 10:31                  |
    /// | done                 | sent at 11:00, then 10:40              |
    /// | failed               | failed at 9:15, then yesterday's       |
    pub fn with_status(&self, statuses: &[Status]) -> rusqlite::Result<Vec<Schedule>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT * FROM schedules WHERE status IN (SELECT value FROM json_each(?1))
             ORDER BY CASE WHEN status IN ('scheduled', 'sending') THEN due_at
                     ELSE -updated_at END,
                 rowid",
        )?;
        let rows = statement.query_map([statuses_json(statuses)], Schedule::from_row)?;
        rows.collect()
    }

    /// How many schedules are in any of `statuses`, e.g. 3 scheduled or sending.
    pub fn count(&self, statuses: &[Status]) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            "SELECT count(*) FROM schedules WHERE status IN (SELECT value FROM json_each(?1))",
            [statuses_json(statuses)],
            |row| row.get(0),
        )
    }

    /// Claims the waiting schedule of one part of a proposal for sending, and returns it, for the
    /// caller to send what it holds. `None`, claiming nothing, when that part has none waiting
    /// (another sender claimed it first, or it was cancelled); the caller must then not send it.
    /// Whatever the proposal's status: a schedule waits because the user chose to send it. One
    /// UPDATE, so two senders cannot both get it: the second finds it `sending` and changes
    /// nothing.
    pub fn claim(&self, proposal_id: &str, part: Part) -> rusqlite::Result<Option<Schedule>> {
        self.db
            .connection()
            .query_row(
                "UPDATE schedules SET status = 'sending', updated_at = ?3
                 WHERE proposal_id = ?1 AND part = ?2 AND status = 'scheduled'
                 RETURNING *",
                params![proposal_id, part, now()],
                Schedule::from_row,
            )
            .optional()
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

    /// Schedules what a failed schedule held again, due `at`, as a schedule of its own; the
    /// failed one stays, as what happened. False, scheduling nothing, when it did not fail, its
    /// part is scheduled again already, or was made on LinkedIn since.
    pub fn retry(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let connection = self.db.connection();
        let failed = connection
            .query_row(
                "SELECT * FROM schedules AS failed WHERE id = ?1 AND status = 'failed'
                     AND NOT EXISTS (
                         SELECT 1 FROM engagements
                         JOIN proposals ON proposals.activity_id = engagements.activity_id
                         WHERE proposals.id = failed.proposal_id
                             AND engagements.part = failed.part
                             AND engagements.undone_at IS NULL)",
                [id],
                Schedule::from_row,
            )
            .optional()?;
        let Some(failed) = failed else {
            return Ok(false);
        };
        schedule(&connection, &failed.proposal_id, &failed.content, at)
    }

    /// Cancels a waiting schedule; false once it is being sent or finished.
    pub fn cancel(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE schedules SET status = 'cancelled', updated_at = ?2
             WHERE id = ?1 AND status = 'scheduled'",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Whether a part is being sent now (claimed by a sender, not yet recorded), so an update
    /// waits rather than cutting it off.
    pub fn sending(&self) -> rusqlite::Result<bool> {
        self.db.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM schedules WHERE status = 'sending')",
            [],
            |row| row.get(0),
        )
    }
}

// Statuses as one JSON array, which SQLite's json_each reads as rows: one parameter, however
// many statuses. `[Scheduled, Sending]` → `["scheduled","sending"]`; none → `[]`.
fn statuses_json(statuses: &[Status]) -> String {
    let quoted: Vec<String> = statuses
        .iter()
        .map(|status| format!("\"{}\"", status.as_str()))
        .collect();
    format!("[{}]", quoted.join(","))
}

/// Schedules `content` of a proposal for `due_at` on `connection`, which may be a transaction
/// the caller holds (as the proposals do). False, scheduling nothing, while the same part of it
/// is already waiting or being sent: it keeps its time, e.g. a like planned on its own at 10:05
/// stays at 10:05 when the post is approved with a like at 10:14.
pub(crate) fn schedule(
    connection: &Connection,
    proposal_id: &str,
    content: &Content,
    due_at: i64,
) -> rusqlite::Result<bool> {
    let at = now();
    let added = connection.execute(
        "INSERT INTO schedules (id, proposal_id, part, reaction, text, due_at, created_at,
             updated_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7
         WHERE NOT EXISTS (
             SELECT 1 FROM schedules
             WHERE proposal_id = ?2 AND part = ?3 AND status IN ('scheduled', 'sending'))",
        params![
            new_id(),
            proposal_id,
            content.part(),
            content.reaction(),
            content.text(),
            due_at,
            at,
        ],
    )?;
    Ok(added == 1)
}

/// Cancels a proposal's schedules still waiting, of one part or (`None`) of every part, on
/// `connection`; one being sent goes on. Returns how many.
pub(crate) fn cancel_waiting(
    connection: &Connection,
    proposal_id: &str,
    part: Option<Part>,
) -> rusqlite::Result<usize> {
    connection.execute(
        "UPDATE schedules SET status = 'cancelled', updated_at = ?3
         WHERE proposal_id = ?1 AND (?2 IS NULL OR part = ?2) AND status = 'scheduled'",
        params![proposal_id, part, now()],
    )
}

/// Schedules again, on `connection`, each part of a proposal whose latest schedule failed, at
/// the time it had, as the proposal is retried: it goes out next. A part scheduled since, or
/// made on LinkedIn since (by hand), is left alone. Returns how many it scheduled.
///
/// | part's schedules, oldest first | made on LinkedIn | after                         |
/// | ------------------------------ | ---------------- | ----------------------------- |
/// | comment failed                 | nothing          | comment failed, comment again |
/// | like failed, like done         | the like         | as it was                     |
/// | like failed                    | liked by hand    | as it was                     |
pub(crate) fn reschedule_failed(
    connection: &Connection,
    proposal_id: &str,
) -> rusqlite::Result<usize> {
    let failed: Vec<Schedule> = {
        let mut statement = connection.prepare(
            "SELECT * FROM schedules AS failed
             WHERE proposal_id = ?1 AND status = 'failed'
                 AND NOT EXISTS (
                     SELECT 1 FROM schedules AS later
                     WHERE later.proposal_id = failed.proposal_id AND later.part = failed.part
                         AND later.rowid > failed.rowid)
                 AND NOT EXISTS (
                     SELECT 1 FROM engagements
                     JOIN proposals ON proposals.activity_id = engagements.activity_id
                     WHERE proposals.id = failed.proposal_id AND engagements.part = failed.part
                         AND engagements.undone_at IS NULL)",
        )?;
        let rows = statement.query_map([proposal_id], Schedule::from_row)?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut scheduled = 0;
    for schedule in &failed {
        if self::schedule(connection, proposal_id, &schedule.content, schedule.due_at)? {
            scheduled += 1;
        }
    }
    Ok(scheduled)
}

/// Changes the reaction a proposal's reaction schedule still waiting will give, on `connection`,
/// as the user changes it in review: a like planned on its own at 10:05 becomes a celebrate, still
/// at 10:05. Returns how many it changed: 0 or 1.
pub(crate) fn retarget_reaction(
    connection: &Connection,
    proposal_id: &str,
    reaction: Reaction,
) -> rusqlite::Result<usize> {
    connection.execute(
        "UPDATE schedules SET reaction = ?2, updated_at = ?3
         WHERE proposal_id = ?1 AND part = 'reaction' AND status = 'scheduled'",
        params![proposal_id, reaction, now()],
    )
}

/// Finishes a schedule that was sent, on `connection`: `done`, as `engagement_id`, or
/// `cancelled` when what it sent was recorded already (the user made it by hand meanwhile), so
/// it points at no engagement of its own. False when it was not being sent.
pub(crate) fn finish(
    connection: &Connection,
    id: &str,
    engagement_id: Option<&str>,
) -> rusqlite::Result<bool> {
    let changed = connection.execute(
        "UPDATE schedules
         SET status = CASE WHEN ?2 IS NULL THEN 'cancelled' ELSE 'done' END,
             engagement_id = ?2, updated_at = ?3
         WHERE id = ?1 AND status = 'sending'",
        params![id, engagement_id, now()],
    )?;
    Ok(changed == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::engagements::{Made, Source};
    use crate::models::proposals::fixtures::{being_written, in_review};
    use crate::models::proposals::{Action, Reaction};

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

    // A proposal's schedules' statuses, in the order they were made.
    fn statuses(db: &Database, proposal: &str) -> Vec<Status> {
        db.schedules()
            .for_proposal(proposal)
            .unwrap()
            .iter()
            .map(|schedule| schedule.status)
            .collect()
    }

    // Runs `change` on the database's connection, as the proposals do in their transactions.
    fn on<T>(db: &Database, change: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> T {
        change(&db.connection()).unwrap()
    }

    #[test]
    fn claims_a_waiting_part_once_and_finishes_it_as_its_engagement() {
        let db = Database::open_in_memory().unwrap();
        let proposal = in_review(&db, Reaction::Like, Action::None);
        db.schedules().add(&proposal, &like(), 1_000).unwrap();

        let claimed = db
            .schedules()
            .claim(&proposal, Part::Reaction)
            .unwrap()
            .unwrap();
        // Claimed once only: a second sender must not send it too.
        assert_eq!(
            db.schedules().claim(&proposal, Part::Reaction).unwrap(),
            None
        );
        assert!(db.schedules().sending().unwrap());

        let activity_id = db.proposals().get(&proposal).unwrap().unwrap().activity_id;
        let made = Made {
            activity_id,
            content: like(),
            linkedin_urn: None,
            source: Source::Schedule,
            made_at: 6_000,
        };
        let engagement = db.engagements().record(&made).unwrap().unwrap();
        assert!(on(&db, |connection| finish(
            connection,
            &claimed.id,
            Some(&engagement.id)
        )));

        let sent = db.schedules().for_proposal(&proposal).unwrap().remove(0);
        assert_eq!(sent.status, Status::Done);
        assert_eq!(sent.engagement_id, Some(engagement.id));
        assert!(!db.schedules().sending().unwrap());
    }

    #[test]
    fn keeps_one_waiting_schedule_per_part_of_a_proposal() {
        let db = Database::open_in_memory().unwrap();
        let proposal = being_written(&db);
        let first = db.schedules().add(&proposal, &like(), 1_000).unwrap();

        assert!(db.schedules().add(&proposal, &like(), 2_000).is_err());
        // Scheduling a part already waiting keeps it at its time.
        assert!(!on(&db, |connection| schedule(
            connection,
            &proposal,
            &like(),
            2_000
        )));

        // Cancelled, it makes room for the part to be scheduled again.
        assert!(db.schedules().cancel(&first.id).unwrap());
        assert!(on(&db, |connection| schedule(
            connection,
            &proposal,
            &like(),
            2_000
        )));
    }

    #[test]
    fn cancels_only_what_is_still_waiting() {
        let db = Database::open_in_memory().unwrap();
        let proposal = in_review(&db, Reaction::Like, Action::None);
        let schedule = db.schedules().add(&proposal, &like(), 1_000).unwrap();
        db.schedules()
            .add(&proposal, &Content::Repost, 2_000)
            .unwrap();
        db.schedules().claim(&proposal, Part::Reaction).unwrap();

        assert!(!db.schedules().cancel(&schedule.id).unwrap());
        assert_eq!(
            on(&db, |connection| cancel_waiting(
                connection, &proposal, None
            )),
            1
        );
        assert!(
            db.schedules()
                .fail(&schedule.id, "Publora is down")
                .unwrap()
        );

        assert_eq!(
            statuses(&db, &proposal),
            [Status::Failed, Status::Cancelled]
        );
        let failed = db.schedules().for_proposal(&proposal).unwrap().remove(0);
        assert_eq!(failed.error.as_deref(), Some("Publora is down"));
    }

    #[test]
    fn schedules_again_only_a_part_that_failed_last_and_was_not_made_since() {
        let db = Database::open_in_memory().unwrap();
        let proposal = in_review(&db, Reaction::Like, Action::None);
        db.schedules().add(&proposal, &like(), 1_000).unwrap();
        db.schedules()
            .add(&proposal, &comment("Nice"), 2_000)
            .unwrap();
        for part in [Part::Reaction, Part::Comment] {
            let claimed = db.schedules().claim(&proposal, part).unwrap().unwrap();
            db.schedules().fail(&claimed.id, "Publora is down").unwrap();
        }
        // The like was made by hand since; the comment was not.
        let activity_id = db.proposals().get(&proposal).unwrap().unwrap().activity_id;
        let liked = Made {
            activity_id,
            content: like(),
            linkedin_urn: None,
            source: Source::Extension,
            made_at: 3_000,
        };
        db.engagements().record(&liked).unwrap();

        assert_eq!(
            on(&db, |connection| reschedule_failed(connection, &proposal)),
            1
        );

        let again = db.schedules().for_proposal(&proposal).unwrap().remove(2);
        assert_eq!((again.content, again.due_at), (comment("Nice"), 2_000));
        assert_eq!(again.status, Status::Scheduled);
    }

    #[test]
    fn gives_a_waiting_reaction_the_one_the_user_chose() {
        let db = Database::open_in_memory().unwrap();
        let proposal = in_review(&db, Reaction::Like, Action::None);
        db.schedules().add(&proposal, &like(), 1_000).unwrap();

        on(&db, |connection| {
            retarget_reaction(connection, &proposal, Reaction::Celebrate)
        });

        let schedule = db.schedules().for_proposal(&proposal).unwrap().remove(0);
        assert_eq!(
            (schedule.content, schedule.due_at),
            (
                Content::Reaction {
                    reaction: Reaction::Celebrate
                },
                1_000
            )
        );
    }

    // What is still to go out lists soonest due first; what is finished, latest changed first.
    #[test]
    fn lists_by_status_the_queue_soonest_first() {
        let db = Database::open_in_memory().unwrap();
        let first = in_review(&db, Reaction::Like, Action::None);
        let second = in_review(&db, Reaction::Like, Action::None);
        let later = db.schedules().add(&first, &like(), 2_000).unwrap();
        let sooner = db.schedules().add(&second, &like(), 1_000).unwrap();
        let repost = db.schedules().add(&first, &Content::Repost, 3_000).unwrap();
        db.schedules().cancel(&repost.id).unwrap();
        let ids = |statuses: &[Status]| -> Vec<String> {
            db.schedules()
                .with_status(statuses)
                .unwrap()
                .into_iter()
                .map(|schedule| schedule.id)
                .collect()
        };

        assert_eq!(
            ids(&[Status::Scheduled, Status::Sending]),
            [sooner.id, later.id]
        );
        assert_eq!(ids(&[Status::Cancelled]), [repost.id]);
        assert!(ids(&[]).is_empty());
    }

    #[test]
    fn refuses_a_proposal_that_does_not_exist() {
        let db = Database::open_in_memory().unwrap();

        assert!(db.schedules().add("nowhere", &like(), 1_000).is_err());
    }
}
