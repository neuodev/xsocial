//! What the app is to send through Publora for a member, and when: one [`Schedule`] per part of
//! an approved proposal (its reaction, repost or comment), each with what it sends and when it
//! is due. Each member's own: sent on their LinkedIn account. See migrations/0010_schedules.sql,
//! and the desktop's models/schedules.rs and models/proposals/queue.rs, which these follow.
//!
//! A part is scheduled once at a time: a statement adds it only while the same part of its
//! proposal is not waiting or being sent already (the table's `schedules_open` index keeps it
//! so, whatever comes at once). When it is due is decided before, in Rust (src/schedules.rs,
//! `xsocial_core::pacing`), from the member's queue as [`Schedules::queue`] and
//! [`Schedules::made_since`] read it.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::engagements::{Content, Part, Reaction};
use xsocial_core::pacing::Day;
use xsocial_core::schedules::Status;

use super::proposals::{Holding, guarded, held};
use super::{Db, changes, json, ms, optional};

pub struct Schedules<'a> {
    pub(super) db: &'a Db,
}

/// One part of an approved proposal, to send through Publora, as the desktop's `Schedule`, with
/// the activity it engages with. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "memberId": "…", "proposalId": "…", "activityId": "…", "part": "comment",
///   "text": "Well said!", "dueAt": 1791000000000, "status": "scheduled", "engagementId": null,
///   "error": null, "createdAt": 1790999000000, "updatedAt": 1790999000000 }
/// ```
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    /// Whose LinkedIn account sends it.
    pub member_id: String,
    pub proposal_id: String,
    pub activity_id: String,
    #[serde(flatten)]
    pub content: Content,
    /// When it is to be sent, in milliseconds.
    pub due_at: i64,
    pub status: Status,
    /// What sending it did on LinkedIn, once done.
    pub engagement_id: Option<String>,
    /// Why sending it failed, e.g. "Publora refused the key".
    pub error: Option<String>,
    /// How many times sending it failed in passing and it went back in the queue
    /// (migrations/0057_attempts.sql): the publisher's alone, never in its JSON.
    #[serde(skip_serializing)]
    pub attempts: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A schedule as D1 answers it: its content in three columns.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    member_id: String,
    proposal_id: String,
    activity_id: String,
    part: Part,
    reaction: Option<Reaction>,
    text: Option<String>,
    due_at: i64,
    status: Status,
    engagement_id: Option<String>,
    error: Option<String>,
    attempts: u32,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn schedule(self) -> worker::Result<Schedule> {
        let content =
            Content::from_columns(self.part, self.reaction, self.text).ok_or_else(|| {
                worker::Error::RustError(format!("schedule {} has half its content", self.id))
            })?;
        Ok(Schedule {
            id: self.id,
            member_id: self.member_id,
            proposal_id: self.proposal_id,
            activity_id: self.activity_id,
            content,
            due_at: self.due_at,
            status: self.status,
            engagement_id: self.engagement_id,
            error: self.error,
            attempts: self.attempts,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

const SCHEDULE: &str = "schedules.id, schedules.member_id AS memberId,
    schedules.proposal_id AS proposalId,
    proposals.activity_id AS activityId, schedules.part, schedules.reaction, schedules.text,
    schedules.due_at AS dueAt, schedules.status, schedules.engagement_id AS engagementId,
    schedules.error, schedules.attempts, schedules.created_at AS createdAt,
    schedules.updated_at AS updatedAt";

/// What [`SCHEDULE`] reads from: each schedule with its proposal.
const SCHEDULE_FROM: &str = "FROM schedules JOIN proposals ON proposals.id = schedules.proposal_id";

/// The order of a member's lists, as one key, ascending: those still to go out (scheduled or
/// sending) soonest due first, the others latest changed first, then by id. `table` is the
/// schedules' name in the query.
fn list_key(table: &str) -> String {
    format!(
        "CASE WHEN {table}.status IN ('scheduled', 'sending') THEN {table}.due_at
             ELSE -{table}.updated_at END,
         {table}.id"
    )
}

/// A part to schedule, with its id, made by the caller.
pub struct NewSchedule<'a> {
    pub id: &'a str,
    pub member: &'a str,
    pub proposal: &'a str,
    pub content: &'a Content,
    pub due_at: i64,
    /// When the API scheduled it.
    pub now: i64,
}

/// One bulk cancel of a member's schedules ([`Schedules::cancel_many`]) or proposals
/// ([`Proposals::cancel_many`](super::proposals::Proposals::cancel_many)): `member`'s still
/// waiting in `org`, all of them with `ids` `None`, else those it names (a JSON array,
/// `["s1","s2"]`), cancelled at `now`.
pub struct BulkCancel<'a> {
    pub org: &'a str,
    pub member: &'a str,
    pub ids: Option<&'a str>,
    pub now: i64,
}

/// A page of schedules, and the schedule the next page starts at; `None` after the last.
#[derive(Debug)]
pub struct Page {
    pub schedules: Vec<Schedule>,
    pub next: Option<String>,
}

/// One part in a member's queue, or made by them, as the pacing counts it: of which proposal,
/// of which lead, and when it is due (or was made).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queued {
    pub proposal_id: String,
    pub lead_id: String,
    pub at: i64,
}

/// The schedules of `result`, the answer to [`Schedules::for_activities_statement`].
pub fn for_activities_from(result: &D1Result) -> worker::Result<Vec<Schedule>> {
    let rows: Vec<Row> = result.results()?;
    rows.into_iter().map(Row::schedule).collect()
}

impl Schedules<'_> {
    /// Schedules `new` in `org`, unless the same part of its proposal is waiting or being sent
    /// already: it keeps its own time, e.g. a like planned on its own at 10:05 stays at 10:05
    /// when the post is approved with a like at 10:14. With `holding`, only while it holds (the
    /// writer planning parts as it answers, `held`); for the caller's batch, whose result for it
    /// changed 1 row when it was scheduled and 0 when not.
    pub fn add<'a>(
        &self,
        org: &'a str,
        new: &'a NewSchedule<'a>,
        holding: Option<&'a Holding<'a>>,
    ) -> worker::Result<D1PreparedStatement> {
        let (guard, guard_values) = match holding {
            Some(holding) => (
                format!("AND {}", held(*holding)),
                guarded(org, new.proposal, holding),
            ),
            None => (
                String::new(),
                [D1Type::Text(org), D1Type::Text(new.proposal), D1Type::Null],
            ),
        };
        let part = new.content.part();
        let [org_value, proposal_value, holding_value] = guard_values;
        self.db.statement(
            &format!(
                "INSERT INTO schedules (id, org_id, member_id, proposal_id, part, reaction, text,
                                        due_at, status, created_at, updated_at)
                 SELECT ?4, ?1, ?5, ?2, ?6, ?7, ?8, ?9, 'scheduled', ?10, ?10
                 WHERE NOT EXISTS (
                     SELECT 1 FROM schedules
                     WHERE proposal_id = ?2 AND part = ?6 AND status IN ('scheduled', 'sending'))
                   {guard}
                 ON CONFLICT DO NOTHING"
            ),
            &[
                org_value,
                proposal_value,
                holding_value,
                D1Type::Text(new.id),
                D1Type::Text(new.member),
                D1Type::Text(part.as_str()),
                optional(new.content.reaction().map(Reaction::as_str)),
                optional(new.content.text()),
                ms(new.due_at),
                ms(new.now),
            ],
        )
    }

    /// `member`'s schedule `id` in `org`.
    pub async fn get(&self, org: &str, member: &str, id: &str) -> worker::Result<Option<Schedule>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCHEDULE} {SCHEDULE_FROM}
                     WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                       AND schedules.id = ?3"
                ),
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::schedule).transpose()
    }

    /// The statement reading `member`'s schedules of the proposals answering `org`'s activities
    /// `activities` (a JSON array of ids), in the order [`Self::for_proposal`] lists one
    /// proposal's: sent in a batch with the rest of the cards' (review.rs, `cards_of`), read back
    /// by [`for_activities_from`].
    pub fn for_activities_statement(
        &self,
        org: &str,
        member: &str,
        activities: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            &format!(
                "SELECT {SCHEDULE} {SCHEDULE_FROM}
                 WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                   AND proposals.activity_id IN (SELECT value FROM json_each(?3))
                 ORDER BY schedules.created_at, schedules.due_at, schedules.id"
            ),
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(activities),
            ],
        )
    }

    /// `member`'s schedules of `org`'s proposal `proposal`, the earliest made first, finished
    /// ones included; those made together (one choice's parts) in the order they go out.
    pub async fn for_proposal(
        &self,
        org: &str,
        member: &str,
        proposal: &str,
    ) -> worker::Result<Vec<Schedule>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCHEDULE} {SCHEDULE_FROM}
                     WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                       AND schedules.proposal_id = ?3
                     ORDER BY schedules.created_at, schedules.due_at, schedules.id"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(proposal),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::schedule).collect()
    }

    /// A page of `member`'s schedules in `org` in any of `statuses`, in [`list_key`]'s order:
    /// up to `limit`, from the schedule `from` on (the first when `None`). Compared by its place
    /// in the order as it stands; an unknown `from` gives an empty page.
    ///
    /// | statuses             | order                                  |
    /// | -------------------- | -------------------------------------- |
    /// | scheduled, sending   | due 10:14, then 10:31                  |
    /// | done                 | sent at 11:00, then 10:40              |
    pub async fn page(
        &self,
        org: &str,
        member: &str,
        statuses: &[Status],
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let (order, start) = (list_key("schedules"), list_key("start"));
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCHEDULE} {SCHEDULE_FROM}
                     WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                       AND schedules.status IN (SELECT value FROM json_each(?3))
                       AND (?4 IS NULL OR ({order}) >= (
                             SELECT {start} FROM schedules AS start
                             WHERE start.org_id = ?1 AND start.member_id = ?2
                               AND start.id = ?4))
                     ORDER BY {order}
                     LIMIT ?5"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&statuses_json(statuses)?),
                    optional(from),
                    // One more than the page holds: if it comes back, the next page starts there.
                    D1Type::Integer(limit as i32 + 1),
                ],
            )?
            .all()
            .await?
            .results()?;
        let mut schedules = rows
            .into_iter()
            .map(Row::schedule)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = schedules.get(limit).map(|schedule| schedule.id.clone());
        schedules.truncate(limit);
        Ok(Page { schedules, next })
    }

    /// How many of `member`'s schedules in `org` are in any of `statuses`, e.g. 3 scheduled or
    /// sending.
    pub async fn count(&self, org: &str, member: &str, statuses: &[Status]) -> worker::Result<i64> {
        #[derive(Deserialize)]
        struct Count {
            count: i64,
        }
        let counted: Option<Count> = self
            .db
            .statement(
                "SELECT count(*) AS count FROM schedules
                 WHERE org_id = ?1 AND member_id = ?2
                   AND status IN (SELECT value FROM json_each(?3))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&statuses_json(statuses)?),
                ],
            )?
            .first(None)
            .await?;
        Ok(counted.map_or(0, |counted| counted.count))
    }

    /// Cancels `member`'s schedule `id` in `org` at `now`, while it is still waiting; false once
    /// it is being sent or finished.
    pub async fn cancel(
        &self,
        org: &str,
        member: &str,
        id: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?4
                 WHERE org_id = ?1 AND member_id = ?2 AND id = ?3 AND status = 'scheduled'",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(id),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Cancels at once `cancel.member`'s schedules still waiting in `cancel.org`, all of them or
    /// those `cancel.ids` names, in one statement however many they are; returns
    /// their ids, in no particular order. One being sent or finished, another member's, or
    /// unknown, is passed over: 300 waiting, all cancelled → their 300 ids; asked again → none.
    pub async fn cancel_many(&self, cancel: &BulkCancel<'_>) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let ids: Vec<Id> = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?3
                 WHERE org_id = ?1 AND member_id = ?2 AND status = 'scheduled'
                   AND (?4 IS NULL OR id IN (SELECT value FROM json_each(?4)))
                 RETURNING id",
                &[
                    D1Type::Text(cancel.org),
                    D1Type::Text(cancel.member),
                    ms(cancel.now),
                    optional(cancel.ids),
                ],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids.into_iter().map(|id| id.id).collect())
    }

    /// Schedules again, as `again`, due `at`, what `member`'s failed schedule `failed` in `org`
    /// held; the failed one stays, as what happened. False, scheduling nothing, when it did not
    /// fail, its part is waiting again already, or was made on LinkedIn since by `member` (a
    /// reaction taken back since does not count).
    pub async fn retry(
        &self,
        org: &str,
        member: &str,
        failed: &str,
        again: &str,
        at: i64,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "INSERT INTO schedules (id, org_id, member_id, proposal_id, part, reaction, text,
                                        due_at, status, created_at, updated_at)
                 SELECT ?4, failed.org_id, failed.member_id, failed.proposal_id, failed.part,
                        failed.reaction, failed.text, ?5, 'scheduled', ?6, ?6
                 FROM schedules AS failed
                 WHERE failed.org_id = ?1 AND failed.member_id = ?2 AND failed.id = ?3
                   AND failed.status = 'failed'
                   AND NOT EXISTS (
                       SELECT 1 FROM schedules AS open
                       WHERE open.proposal_id = failed.proposal_id AND open.part = failed.part
                         AND open.status IN ('scheduled', 'sending'))
                   AND NOT EXISTS (
                       SELECT 1 FROM engagements
                       JOIN proposals ON proposals.activity_id = engagements.activity_id
                       WHERE proposals.id = failed.proposal_id
                         AND engagements.member_id = failed.member_id
                         AND engagements.part = failed.part
                         AND engagements.undone_at IS NULL)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(failed),
                    D1Type::Text(again),
                    ms(at),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Cancels at `now` `member`'s schedules of `part` still waiting for `org`'s activity
    /// `activity`, as they made that part by hand: it never goes out twice. One being sent goes
    /// on. For the caller's batch.
    pub fn cancel_waiting(
        &self,
        org: &str,
        member: &str,
        activity: &str,
        part: Part,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE schedules SET status = 'cancelled', updated_at = ?5
             WHERE org_id = ?1 AND member_id = ?2 AND part = ?4 AND status = 'scheduled'
               AND proposal_id IN (SELECT id FROM proposals WHERE activity_id = ?3)",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(activity),
                D1Type::Text(part.as_str()),
                ms(now),
            ],
        )
    }

    /// Every part in `member`'s queue in `org`, waiting or being sent, with its lead and when
    /// it is due: what the next part is paced after.
    pub async fn queue(&self, org: &str, member: &str) -> worker::Result<Vec<Queued>> {
        self.db
            .statement(
                "SELECT schedules.proposal_id AS proposalId, activities.lead_id AS leadId,
                        schedules.due_at AS at
                 FROM schedules
                 JOIN proposals ON proposals.id = schedules.proposal_id
                 JOIN activities ON activities.id = proposals.activity_id
                 WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                   AND schedules.status IN ('scheduled', 'sending')",
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .all()
            .await?
            .results()
    }

    /// Every part `member` made on LinkedIn in `org` since `since`, on an activity with a
    /// proposal, with its lead and when it was made, a reaction taken back since included (it
    /// was made): what counts against the most a lead gets a day.
    pub async fn made_since(
        &self,
        org: &str,
        member: &str,
        since: i64,
    ) -> worker::Result<Vec<Queued>> {
        self.db
            .statement(
                "SELECT proposals.id AS proposalId, activities.lead_id AS leadId,
                        engagements.made_at AS at
                 FROM engagements
                 JOIN proposals ON proposals.activity_id = engagements.activity_id
                 JOIN activities ON activities.id = engagements.activity_id
                 WHERE engagements.org_id = ?1 AND engagements.member_id = ?2
                   AND engagements.made_at >= ?3",
                &[D1Type::Text(org), D1Type::Text(member), ms(since)],
            )?
            .all()
            .await?
            .results()
    }
}

// --- The publisher's ------------------------------------------------------------------------

/// A day in milliseconds, which [`Schedules::hold_back`] moves a part by.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// Why a part whose sending was cut short failed: it may or may not be on LinkedIn, and sending
/// it again could make it twice, so the member checks and retries.
pub const INTERRUPTED: &str =
    "sending it was cut short: check LinkedIn before you retry, it may be there already";

/// Every part still to go out of `member` (`?2`) in `org` (`?1`), one row each, as
/// `(id, activity_id, at)`: its proposal, the activity it answers, and when it is due.
const DUE: &str = "SELECT proposals.id, proposals.activity_id, schedules.due_at AS at
     FROM schedules JOIN proposals ON proposals.id = schedules.proposal_id
     WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
       AND schedules.status IN ('scheduled', 'sending')";

/// Every part `member` (`?2`) made on LinkedIn in `org` (`?1`) on an activity with a proposal,
/// one row each, as [`DUE`] lists them, `at` when it was made, a reaction taken back since
/// included (it was made).
const MADE: &str = "SELECT proposals.id, proposals.activity_id, engagements.made_at AS at
     FROM engagements JOIN proposals ON proposals.activity_id = engagements.activity_id
     WHERE engagements.org_id = ?1 AND engagements.member_id = ?2";

/// One moment, or none, as an aggregate answers it.
#[derive(Deserialize)]
struct Moment {
    at: Option<i64>,
}

impl Schedules<'_> {
    /// `org`'s schedule `id`, whoever's: for the publisher, which sends every member's.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Schedule>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCHEDULE} {SCHEDULE_FROM}
                     WHERE schedules.org_id = ?1 AND schedules.id = ?2"
                ),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::schedule).transpose()
    }

    /// Claims `org`'s schedule `id` for sending at `now` as the account `account`
    /// ("linkedin-jane"), which it records: true when it was waiting and no other part of its
    /// proposal is being sent (its parts go out one after the other), and it is now `sending`,
    /// for the caller alone to send. One statement, so two senders cannot both get it.
    pub async fn claim(
        &self,
        org: &str,
        id: &str,
        account: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'sending', account = ?4, updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND status = 'scheduled'
                   AND NOT EXISTS (
                       SELECT 1 FROM schedules AS busy
                       WHERE busy.proposal_id = schedules.proposal_id
                         AND busy.status = 'sending')",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    ms(now),
                    D1Type::Text(account),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Puts `org`'s claimed schedule `id` back in the queue at `now`, waiting again, as LinkedIn
    /// limited its account rather than refused it (the publisher then re-times the queue); false
    /// when it was not being sent.
    pub async fn unclaim(&self, org: &str, id: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'scheduled', updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Every org with a part waiting or being sent, whoever's: what the cron's backstop re-arms
    /// (src/lib.rs, `scheduled`).
    pub async fn orgs_waiting(&self) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Waiting {
            org_id: String,
        }
        let orgs: Vec<Waiting> = self
            .db
            .statement(
                "SELECT DISTINCT org_id AS orgId FROM schedules
                 WHERE status IN ('scheduled', 'sending')",
                &[],
            )?
            .all()
            .await?
            .results()?;
        Ok(orgs.into_iter().map(|waiting| waiting.org_id).collect())
    }

    /// When the publisher made engagements in `org` as the account `account` ("linkedin-jane")
    /// since `since`, the oldest first, whoever's queue each was in: what LinkedIn counts toward
    /// the account's limits, which its pace's ceiling caps (`xsocial_core::limits`). What was made
    /// by hand is not counted.
    pub async fn sent_since(
        &self,
        org: &str,
        account: &str,
        since: i64,
    ) -> worker::Result<Vec<i64>> {
        #[derive(Deserialize)]
        struct Sent {
            at: i64,
        }
        let sent: Vec<Sent> = self
            .db
            .statement(
                "SELECT engagements.made_at AS at FROM schedules
                 JOIN engagements ON engagements.id = schedules.engagement_id
                 WHERE schedules.org_id = ?1 AND schedules.account = ?2
                   AND schedules.status = 'done' AND engagements.made_at > ?3
                 ORDER BY engagements.made_at",
                &[D1Type::Text(org), D1Type::Text(account), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(sent.into_iter().map(|sent| sent.at).collect())
    }

    /// `member`'s schedules in `org` waiting to go out, in the order they go: soonest due first,
    /// then the earliest made, as `(id, due_at)`. What a limit re-times.
    pub async fn waiting(&self, org: &str, member: &str) -> worker::Result<Vec<(String, i64)>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Waiting {
            id: String,
            due_at: i64,
        }
        let waiting: Vec<Waiting> = self
            .db
            .statement(
                "SELECT id, due_at AS dueAt FROM schedules
                 WHERE org_id = ?1 AND member_id = ?2 AND status = 'scheduled'
                 ORDER BY due_at, created_at, id",
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .all()
            .await?
            .results()?;
        Ok(waiting
            .into_iter()
            .map(|waiting| (waiting.id, waiting.due_at))
            .collect())
    }

    /// Moves each of `org`'s schedules in `moves`, `(id, due_at)`, still waiting, to be due then,
    /// at `now`: one statement, however long the queue (a free plan's Worker makes at most 50
    /// queries a run). For the caller's batch: a limit re-times the whole queue at once.
    /// `[("s1", 1792000000000), ("s2", 1792001200000)]` is bound as that JSON array, which
    /// json_each reads as rows, `$[0]` the id and `$[1]` when it is due.
    pub fn move_all(
        &self,
        org: &str,
        moves: &[(String, i64)],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE schedules
             SET due_at = (SELECT json_extract(value, '$[1]') FROM json_each(?2)
                           WHERE json_extract(value, '$[0]') = schedules.id),
                 updated_at = ?3
             WHERE org_id = ?1 AND status = 'scheduled'
               AND id IN (SELECT json_extract(value, '$[0]') FROM json_each(?2))",
            &[D1Type::Text(org), D1Type::Text(&json(moves)?), ms(now)],
        )
    }

    /// Records `org`'s claimed schedule `id` failed at `now`, with why; false when it was not
    /// being sent.
    pub async fn fail(&self, org: &str, id: &str, error: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'failed', error = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(error),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Finishes `org`'s claimed schedule `id` at `now`, once what it sent is recorded: `done`, as
    /// the engagement `engagement`, or `cancelled` when that was not recorded (the member made
    /// the same by hand meanwhile), pointing at no engagement of its own. For the caller's
    /// batch, after the statement recording the engagement.
    pub fn finish(
        &self,
        org: &str,
        id: &str,
        engagement: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE schedules
             SET status = CASE WHEN EXISTS (SELECT 1 FROM engagements WHERE id = ?3)
                               THEN 'done' ELSE 'cancelled' END,
                 engagement_id = (SELECT id FROM engagements WHERE id = ?3),
                 updated_at = ?4
             WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(engagement),
                ms(now),
            ],
        )
    }

    /// Recovers at `now` `org`'s schedules claimed before `before` and still being sent, whose
    /// sender stopped mid-send, in one batch: a reaction goes back in the queue, due now, one
    /// attempt more (giving it twice changes nothing on LinkedIn), while it has had fewer than
    /// `most_attempts`; anything else fails ([`INTERRUPTED`]): a comment or a repost may be on
    /// LinkedIn already. How many changed.
    ///
    /// | part     | attempts before | becomes                        |
    /// | -------- | --------------- | ------------------------------ |
    /// | reaction | 0, 1, 2         | scheduled, due now, attempts+1 |
    /// | reaction | 3 (the most)    | failed, `INTERRUPTED`          |
    /// | comment  | any             | failed, `INTERRUPTED`          |
    pub async fn recover_interrupted_sends(
        &self,
        org: &str,
        before: i64,
        most_attempts: u32,
        now: i64,
    ) -> worker::Result<usize> {
        let recovery_results = self
            .db
            .batch_results(vec![
                self.db.statement(
                    "UPDATE schedules
                     SET status = 'scheduled', due_at = ?3, attempts = attempts + 1,
                         updated_at = ?3
                     WHERE org_id = ?1 AND status = 'sending' AND updated_at < ?2
                       AND part = 'reaction' AND attempts < ?4",
                    &[
                        D1Type::Text(org),
                        ms(before),
                        ms(now),
                        D1Type::Integer(i32::try_from(most_attempts).unwrap_or(i32::MAX)),
                    ],
                )?,
                self.db.statement(
                    "UPDATE schedules SET status = 'failed', error = ?4, updated_at = ?3
                     WHERE org_id = ?1 AND status = 'sending' AND updated_at < ?2",
                    &[
                        D1Type::Text(org),
                        ms(before),
                        ms(now),
                        D1Type::Text(INTERRUPTED),
                    ],
                )?,
            ])
            .await?;
        let mut recovered_count = 0;
        for recovery_result in &recovery_results {
            recovered_count += changes(recovery_result)?;
        }
        Ok(recovered_count)
    }

    /// Puts `org`'s claimed schedule `id` back in the queue at `now`, due at `due_at`, one
    /// attempt more: sending it failed in passing, to be tried again then. False when it was no
    /// longer being sent.
    pub async fn retry_later(
        &self,
        org: &str,
        id: &str,
        due_at: i64,
        now: i64,
    ) -> worker::Result<bool> {
        let requeued = self
            .db
            .statement(
                "UPDATE schedules
                 SET status = 'scheduled', due_at = ?3, attempts = attempts + 1, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
                &[D1Type::Text(org), D1Type::Text(id), ms(due_at), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&requeued)? == 1)
    }

    /// The members of `org` with a part waiting that is due by `now`; an advocate's parts are no
    /// member's.
    pub async fn due_members(&self, org: &str, now: i64) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Member {
            member: String,
        }
        let members: Vec<Member> = self
            .db
            .statement(
                "SELECT DISTINCT member_id AS member FROM schedules
                 WHERE org_id = ?1 AND status = 'scheduled' AND due_at <= ?2
                   AND member_id IS NOT NULL",
                &[D1Type::Text(org), ms(now)],
            )?
            .all()
            .await?
            .results()?;
        Ok(members.into_iter().map(|member| member.member).collect())
    }

    /// `member`'s part in `org` to send next: the waiting one due earliest by `now`, whose
    /// proposal has no part being sent; `None` when nothing is due yet.
    ///
    /// | due                                  | now   | next        |
    /// | ------------------------------------ | ----- | ----------- |
    /// | like 12:20, comment 12:55            | 12:30 | the like    |
    /// | like 12:20, comment 12:55            | 12:10 | nothing     |
    /// | like 12:20 (sending), comment 12:15  | 12:30 | nothing     |
    pub async fn next_due(
        &self,
        org: &str,
        member: &str,
        now: i64,
    ) -> worker::Result<Option<Schedule>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {SCHEDULE} {SCHEDULE_FROM}
                     WHERE schedules.org_id = ?1 AND schedules.member_id = ?2
                       AND schedules.status = 'scheduled' AND schedules.due_at <= ?3
                       AND NOT EXISTS (
                           SELECT 1 FROM schedules AS busy
                           WHERE busy.proposal_id = schedules.proposal_id
                             AND busy.status = 'sending')
                     ORDER BY schedules.due_at, schedules.created_at, schedules.id
                     LIMIT 1"
                ),
                &[D1Type::Text(org), D1Type::Text(member), ms(now)],
            )?
            .first(None)
            .await?;
        row.map(Row::schedule).transpose()
    }

    /// When the next of `org`'s waiting parts falls due after `now`; `None` when none waits.
    pub async fn next_due_after(&self, org: &str, now: i64) -> worker::Result<Option<i64>> {
        self.moment(
            "SELECT min(due_at) AS at FROM schedules
             WHERE org_id = ?1 AND status = 'scheduled' AND due_at > ?2",
            &[D1Type::Text(org), ms(now)],
        )
        .await
    }

    /// When the part of `org`'s that has been sending the longest was claimed; `None` when none
    /// is being sent.
    pub async fn oldest_sending(&self, org: &str) -> worker::Result<Option<i64>> {
        self.moment(
            "SELECT min(updated_at) AS at FROM schedules
             WHERE org_id = ?1 AND status = 'sending'",
            &[D1Type::Text(org)],
        )
        .await
    }

    /// When `member` last acted on LinkedIn in `org` on an activity with a proposal, through the
    /// publisher or by hand, so the next part, whichever kind, keeps its gap after it
    /// (`xsocial_core::pacing`); `None` before the first. E.g. a comment published at 11:00 and
    /// a like at 11:15 → 11:15.
    pub async fn last_acted(&self, org: &str, member: &str) -> worker::Result<Option<i64>> {
        self.moment(
            &format!("SELECT max(at) AS at FROM ({MADE})"),
            &[D1Type::Text(org), D1Type::Text(member)],
        )
        .await
    }

    /// Holds back to a later day `member`'s proposals in `org` whose lead had `limit` others go
    /// out on `today` (their daily limit): one with a part due by `now`, none of its parts made
    /// today, while `limit` other proposals of its lead had a part made today. Each of its
    /// schedules still due before tomorrow moves by whole days to the same time on the first day
    /// after today, keeping its place in that day's queue. How many proposals were held. The
    /// publisher does this before it picks the next part, so the limit holds even for what was
    /// scheduled before it was set; "Post now" does not go through it. As the desktop's
    /// `Proposals::hold_back`:
    ///
    /// | due                 | Jane's others made today | limit | after                     |
    /// | ------------------- | ------------------------ | ----- | ------------------------- |
    /// | like 14:10 today    | 3                        | 3     | like 14:10 tomorrow       |
    /// | like 14:10 today    | 2                        | 3     | as it was: it goes today  |
    /// | like 9:05 yesterday | 3                        | 3     | like 9:05 tomorrow        |
    pub async fn hold_back(
        &self,
        org: &str,
        member: &str,
        now: i64,
        limit: u32,
        today: Day,
    ) -> worker::Result<usize> {
        #[derive(Deserialize)]
        struct Held {
            id: String,
        }
        let held: Vec<Held> = self
            .db
            .statement(
                &format!(
                    "WITH due AS ({DUE}), made AS ({MADE})
                     SELECT DISTINCT due.id FROM due
                     JOIN activities ON activities.id = due.activity_id
                     WHERE due.at <= ?3
                       AND NOT EXISTS (
                           SELECT 1 FROM schedules
                           WHERE schedules.proposal_id = due.id AND schedules.status = 'sending')
                       AND NOT EXISTS (
                           SELECT 1 FROM made AS own
                           WHERE own.id = due.id AND own.at >= ?4 AND own.at < ?5)
                       AND (SELECT count(DISTINCT made.id) FROM made
                            JOIN activities AS theirs ON theirs.id = made.activity_id
                            WHERE theirs.lead_id = activities.lead_id AND made.id <> due.id
                              AND made.at >= ?4 AND made.at < ?5) >= ?6"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    ms(now),
                    ms(today.start),
                    ms(today.end),
                    D1Type::Integer(limit as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        if held.is_empty() {
            return Ok(0);
        }
        let ids: Vec<&str> = held.iter().map(|held| held.id.as_str()).collect();
        // E.g. due at 9:05 yesterday, with today ending at midnight: moved by
        // ceil((midnight - 9:05 yesterday) / a day) = 2 days, to 9:05 tomorrow. Cast, as D1
        // binds numbers as floats, whose division would not round.
        self.db
            .statement(
                "UPDATE schedules
                 SET due_at = due_at + CAST((?4 - due_at + ?5 - 1) / ?5 AS INTEGER) * ?5,
                     updated_at = ?6
                 WHERE org_id = ?1 AND member_id = ?2 AND status = 'scheduled' AND due_at < ?4
                   AND proposal_id IN (SELECT value FROM json_each(?3))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&json(&ids)?),
                    ms(today.end),
                    ms(DAY),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(held.len())
    }

    /// The one moment `sql` answers as `at`.
    async fn moment(&self, sql: &str, values: &[D1Type<'_>]) -> worker::Result<Option<i64>> {
        let moment: Option<Moment> = self.db.statement(sql, values)?.first(None).await?;
        Ok(moment.and_then(|moment| moment.at))
    }
}

// --- Boosts ---------------------------------------------------------------------------------

/// One part of a publication's boost (docs/advocacy.md, §4): an advocate's reaction, repost or
/// comment on one channel's post of it, a schedule like a lead's. In JSON, its content's fields
/// sit beside the others:
///
/// ```json
/// { "id": "…", "advocateId": "…", "publicationId": "…", "channel": "linkedin-jane",
///   "part": "reaction", "reaction": "like", "dueAt": 1791000000000, "status": "scheduled",
///   "account": null, "error": null, "createdAt": 1790999000000, "updatedAt": 1790999000000 }
/// ```
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostPart {
    pub id: String,
    /// The advocate whose account sends it.
    pub advocate_id: String,
    pub publication_id: String,
    /// The channel whose post it engages on: "linkedin-Tz9W5i6ZYG".
    pub channel: String,
    #[serde(flatten)]
    pub content: Content,
    /// When it is to be sent, in milliseconds.
    pub due_at: i64,
    pub status: Status,
    /// The account it went out as, once claimed.
    pub account: Option<String>,
    /// Why sending it failed.
    pub error: Option<String>,
    /// How many times sending it failed in passing (0057): the publisher's alone.
    #[serde(skip_serializing)]
    pub attempts: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A boost's part as D1 answers it: its content in three columns.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoostPartRow {
    id: String,
    advocate_id: String,
    publication_id: String,
    channel: String,
    part: Part,
    reaction: Option<Reaction>,
    text: Option<String>,
    due_at: i64,
    status: Status,
    account: Option<String>,
    error: Option<String>,
    attempts: u32,
    created_at: i64,
    updated_at: i64,
}

impl BoostPartRow {
    fn boost_part(self) -> worker::Result<BoostPart> {
        let content =
            Content::from_columns(self.part, self.reaction, self.text).ok_or_else(|| {
                worker::Error::RustError(format!("boost part {} has half its content", self.id))
            })?;
        Ok(BoostPart {
            id: self.id,
            advocate_id: self.advocate_id,
            publication_id: self.publication_id,
            channel: self.channel,
            content,
            due_at: self.due_at,
            status: self.status,
            account: self.account,
            error: self.error,
            attempts: self.attempts,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// The columns of a [`BoostPartRow`], as its fields are named.
const BOOST_PART: &str = "id, advocate_id AS advocateId, publication_id AS publicationId,
    channel, part, reaction, text, due_at AS dueAt, status, account, error, attempts,
    created_at AS createdAt, updated_at AS updatedAt";

/// A failed boost part tried again: the failed one's id, the new one's, and when (it is due
/// then).
pub struct BoostPartRetry<'a> {
    pub failed_id: &'a str,
    pub new_id: &'a str,
    pub now: i64,
}

/// A claimed part put back in the queue: which, when it is due again, and when it was put back.
pub struct Requeue<'a> {
    pub id: &'a str,
    pub due_at: i64,
    pub now: i64,
}

/// A part to plan in a boost, its id and time made by the caller.
pub struct NewBoostPart<'a> {
    pub id: &'a str,
    pub advocate_id: &'a str,
    pub content: &'a Content,
    pub due_at: i64,
}

/// The parts to plan on one channel's post of a publication: Publora's post group id, the channel
/// ("linkedin-jane"), the parts, and when they are planned.
pub struct ChannelBoostParts<'a> {
    pub publication: &'a str,
    pub channel: &'a str,
    pub parts: &'a [NewBoostPart<'a>],
    pub now: i64,
}

/// A publication's boost moved with it, rescheduled: its post group id, by how much (from 09:00
/// to 11:00 is +2 hours, in milliseconds), and when.
pub struct BoostShift<'a> {
    pub publication: &'a str,
    pub shift_ms: i64,
    pub now: i64,
}

impl Schedules<'_> {
    /// Plans `channel_parts` in `org`, in one statement, for the caller's batch; a part the
    /// advocate has waiting on that post already keeps its own time (planning again changes
    /// nothing).
    pub fn add_boost_parts(
        &self,
        org: &str,
        channel_parts: &ChannelBoostParts<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        // One JSON array for all of them: `[{ "id": "…", "advocateId": "…", "part": "reaction",
        // "reaction": "like", "text": null, "dueAt": 1791000000000 }]`.
        let parts_json = json(
            &channel_parts
                .parts
                .iter()
                .map(|part| {
                    serde_json::json!({
                        "id": part.id,
                        "advocateId": part.advocate_id,
                        "part": part.content.part(),
                        "reaction": part.content.reaction(),
                        "text": part.content.text(),
                        "dueAt": part.due_at,
                    })
                })
                .collect::<Vec<_>>(),
        )?;
        // `WHERE true` lets SQLite read `ON CONFLICT` as the upsert's, not the select's.
        self.db.statement(
            "INSERT INTO schedules (id, org_id, advocate_id, publication_id, channel, part,
                                    reaction, text, due_at, status, created_at, updated_at)
             SELECT json_extract(value, '$.id'), ?1, json_extract(value, '$.advocateId'), ?2, ?3,
                    json_extract(value, '$.part'), json_extract(value, '$.reaction'),
                    json_extract(value, '$.text'), json_extract(value, '$.dueAt'), 'scheduled',
                    ?5, ?5
             FROM json_each(?4) WHERE true
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(org),
                D1Type::Text(channel_parts.publication),
                D1Type::Text(channel_parts.channel),
                D1Type::Text(&parts_json),
                ms(channel_parts.now),
            ],
        )
    }

    /// Every part of `org`'s publication `publication`'s boost, on each channel, finished ones
    /// included: by channel, then the soonest due first.
    pub async fn boost_parts(
        &self,
        org: &str,
        publication: &str,
    ) -> worker::Result<Vec<BoostPart>> {
        let rows: Vec<BoostPartRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {BOOST_PART} FROM schedules
                     WHERE org_id = ?1 AND publication_id = ?2
                     ORDER BY channel, due_at, created_at, id"
                ),
                &[D1Type::Text(org), D1Type::Text(publication)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(BoostPartRow::boost_part).collect()
    }

    /// `org`'s boost part `id`, whoever's: for the publisher. `None` for none, or a lead's part.
    pub async fn find_boost_part(&self, org: &str, id: &str) -> worker::Result<Option<BoostPart>> {
        let row: Option<BoostPartRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {BOOST_PART} FROM schedules
                     WHERE org_id = ?1 AND id = ?2 AND publication_id IS NOT NULL"
                ),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(BoostPartRow::boost_part).transpose()
    }

    /// The advocates of `org` with a boost part waiting that is due by `now`.
    pub async fn due_advocates(&self, org: &str, now: i64) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct DueAdvocate {
            advocate: String,
        }
        let due_advocates: Vec<DueAdvocate> = self
            .db
            .statement(
                "SELECT DISTINCT advocate_id AS advocate FROM schedules
                 WHERE org_id = ?1 AND status = 'scheduled' AND due_at <= ?2
                   AND advocate_id IS NOT NULL",
                &[D1Type::Text(org), ms(now)],
            )?
            .all()
            .await?
            .results()?;
        Ok(due_advocates
            .into_iter()
            .map(|due_advocate| due_advocate.advocate)
            .collect())
    }

    /// `advocate`'s boost part in `org` to send next: the waiting one due earliest by `now`;
    /// `None` when nothing is due yet.
    pub async fn next_due_boost_part(
        &self,
        org: &str,
        advocate: &str,
        now: i64,
    ) -> worker::Result<Option<BoostPart>> {
        let row: Option<BoostPartRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {BOOST_PART} FROM schedules
                     WHERE org_id = ?1 AND advocate_id = ?2 AND status = 'scheduled'
                       AND due_at <= ?3
                     ORDER BY due_at, created_at, id
                     LIMIT 1"
                ),
                &[D1Type::Text(org), D1Type::Text(advocate), ms(now)],
            )?
            .first(None)
            .await?;
        row.map(BoostPartRow::boost_part).transpose()
    }

    /// `advocate`'s boost parts in `org` waiting to go out, in the order they go, as
    /// `(id, due_at)`: what a limit on their account re-times, as [`Schedules::waiting`] a
    /// member's.
    pub async fn waiting_for_advocate(
        &self,
        org: &str,
        advocate: &str,
    ) -> worker::Result<Vec<(String, i64)>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Waiting {
            id: String,
            due_at: i64,
        }
        let waiting: Vec<Waiting> = self
            .db
            .statement(
                "SELECT id, due_at AS dueAt FROM schedules
                 WHERE org_id = ?1 AND advocate_id = ?2 AND status = 'scheduled'
                 ORDER BY due_at, created_at, id",
                &[D1Type::Text(org), D1Type::Text(advocate)],
            )?
            .all()
            .await?
            .results()?;
        Ok(waiting
            .into_iter()
            .map(|waiting| (waiting.id, waiting.due_at))
            .collect())
    }

    /// Puts `org`'s claimed part `requeue.id` back in the queue, due at `requeue.due_at`, its
    /// attempts as they were: its post was not out yet, to be looked for again then. False when
    /// it was no longer being sent.
    pub async fn requeue(&self, org: &str, requeue: &Requeue<'_>) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'scheduled', due_at = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
                &[
                    D1Type::Text(org),
                    D1Type::Text(requeue.id),
                    ms(requeue.due_at),
                    ms(requeue.now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Cancels at `now` `org`'s boost part `id` still waiting: one advocate's part taken off one
    /// post. False when it was no longer waiting, or is a lead's.
    pub async fn cancel_boost_part(&self, org: &str, id: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND status = 'scheduled'
                   AND publication_id IS NOT NULL",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Schedules again, due at `retry.now`, as `retry.new_id`, the failed boost part
    /// `retry.failed_id` of `org`: the same advocate's same part on the same post, unless one
    /// waits there already (the table's `schedules_boost_open`). The failed one stays, as its
    /// record. False when it was not a failed boost part, or one waits already.
    pub async fn retry_boost_part(
        &self,
        org: &str,
        retry: &BoostPartRetry<'_>,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "INSERT INTO schedules (id, org_id, advocate_id, publication_id, channel, part,
                                        reaction, text, due_at, status, created_at, updated_at)
                 SELECT ?3, failed.org_id, failed.advocate_id, failed.publication_id,
                        failed.channel, failed.part, failed.reaction, failed.text, ?4,
                        'scheduled', ?4, ?4
                 FROM schedules AS failed
                 WHERE failed.org_id = ?1 AND failed.id = ?2 AND failed.status = 'failed'
                   AND failed.publication_id IS NOT NULL
                 ON CONFLICT DO NOTHING",
                &[
                    D1Type::Text(org),
                    D1Type::Text(retry.failed_id),
                    D1Type::Text(retry.new_id),
                    ms(retry.now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Cancels at `now` `org`'s claimed part `id`: its post is gone, so it goes nowhere. False
    /// when it was no longer being sent.
    pub async fn cancel_claimed(&self, org: &str, id: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND status = 'sending'",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Moves every waiting part of the boost `boost_shift` names, in `org`, as the publication
    /// moved: rescheduled from 09:00 to 11:00, a like due at 09:27 is due at 11:27. For the
    /// caller's batch.
    pub fn shift_boost(
        &self,
        org: &str,
        boost_shift: &BoostShift<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE schedules SET due_at = due_at + ?3, updated_at = ?4
             WHERE org_id = ?1 AND publication_id = ?2 AND status = 'scheduled'",
            &[
                D1Type::Text(org),
                D1Type::Text(boost_shift.publication),
                ms(boost_shift.shift_ms),
                ms(boost_shift.now),
            ],
        )
    }

    /// Cancels at `now` every part of `org`'s publication `publication`'s boost still waiting:
    /// it went back to a draft, or was deleted. One being sent goes on. How many were cancelled.
    pub async fn cancel_boost(
        &self,
        org: &str,
        publication: &str,
        now: i64,
    ) -> worker::Result<usize> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?3
                 WHERE org_id = ?1 AND publication_id = ?2 AND status = 'scheduled'",
                &[D1Type::Text(org), D1Type::Text(publication), ms(now)],
            )?
            .run()
            .await?;
        changes(&result)
    }

    /// Cancels at `now` each waiting part of `org`'s publication `publication`'s boost that the
    /// publication now leaves out (`boost_skips`: "Sara: no repost on this one"); how many.
    pub async fn cancel_skipped_boost_parts(
        &self,
        org: &str,
        publication: &str,
        now: i64,
    ) -> worker::Result<usize> {
        let result = self
            .db
            .statement(
                "UPDATE schedules SET status = 'cancelled', updated_at = ?3
                 WHERE org_id = ?1 AND publication_id = ?2 AND status = 'scheduled'
                   AND EXISTS (SELECT 1 FROM boost_skips AS skips
                               WHERE skips.org_id = schedules.org_id
                                 AND skips.publication_id = schedules.publication_id
                                 AND skips.advocate_id = schedules.advocate_id
                                 AND skips.part = schedules.part)",
                &[D1Type::Text(org), D1Type::Text(publication), ms(now)],
            )?
            .run()
            .await?;
        changes(&result)
    }
}

/// Statuses as one JSON array, which json_each reads as rows: one value, however many statuses.
/// `[Scheduled, Sending]` → `["scheduled","sending"]`; none → `[]`.
fn statuses_json(statuses: &[Status]) -> worker::Result<String> {
    json(statuses)
}
