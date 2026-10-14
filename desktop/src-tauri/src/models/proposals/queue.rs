//! The paced queue the publisher works through (src/publisher.rs): every part scheduled, of
//! every proposal, approved or planned on its own (Settings), one at a time, a gap apart
//! (src/pacing.rs). Each part is a schedule (models::schedules) holding what it sends.
//!
//! A part goes out in four steps:
//!
//! 1. [`Proposals::next_due`] picks the part due earliest, e.g. a like due at 10:14.
//! 2. `claim` (models::schedules) marks its schedule `sending`, so two senders cannot both send
//!    it.
//! 3. Publora makes it on LinkedIn.
//! 4. [`Proposals::sent`] records it as an engagement on the proposal's activity (source
//!    `schedule`), marks the schedule `done`, and publishes the proposal once nothing is left
//!    ([`settle`]). If Publora refused it, `fail` (models::schedules) marks the schedule failed,
//!    and `fail` (write.rs) an approved proposal with it; a post still in review stays there.

use chrono::Local;
use rusqlite::{Connection, OptionalExtension, params};

use super::{Part, Proposal, Proposals, Reaction};
use crate::db::now;
use crate::models::engagements::{self, Content, Made, Source};
use crate::models::schedules::{self, Schedule};
use crate::pacing::{self, Day};

/// A day in milliseconds, which [`Proposals::hold_back`] moves a part by.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// Every part still to go out, one row each, as `(id, activity_id, at)`: its proposal, the
/// activity it answers, and when it is due: its schedules waiting or being sent. A reaction or
/// repost of a proposal approved, or in review when the app makes it on its own (Settings); a
/// comment only once approved.
const DUE: &str = "SELECT proposals.id, proposals.activity_id, schedules.due_at AS at
     FROM schedules JOIN proposals ON proposals.id = schedules.proposal_id
     WHERE schedules.status IN ('scheduled', 'sending') AND (proposals.status = 'queued'
         OR (proposals.status = 'proposed' AND schedules.part <> 'comment'))";

/// Every part made on LinkedIn on a proposal's activity, one row each, as [`DUE`] lists them,
/// `at` when it was made: its engagements, a reaction taken back since included (it was made).
const MADE: &str = "SELECT proposals.id, proposals.activity_id, engagements.made_at AS at
     FROM engagements JOIN proposals ON proposals.activity_id = engagements.activity_id";

/// The lead of the proposal whose id is `?1`.
const LEAD_OF: &str = "SELECT activities.lead_id FROM proposals AS asked
     JOIN activities ON activities.id = asked.activity_id WHERE asked.id = ?1";

impl Proposals<'_> {
    /// The part to make next and its proposal: the one due earliest of any proposal's, if it is
    /// due by `now`; `None` when nothing is due yet. A reaction or repost is made for a proposal
    /// approved, or still in review when the app makes it on its own (Settings); a comment only
    /// once approved. A proposal a sender holds is skipped. Its choices are not read: the
    /// publisher only needs what it sends.
    ///
    /// | due                                  | now   | next      |
    /// | ------------------------------------ | ----- | --------- |
    /// | like 12:20, comment 12:55            | 12:30 | the like  |
    /// | like 12:20, comment 12:55            | 12:10 | nothing   |
    /// | like 12:20 (claimed), comment 12:15  | 12:30 | the comment |
    pub fn next_due(&self, now: i64) -> rusqlite::Result<Option<(Proposal, Part)>> {
        self.db
            .connection()
            .query_row(
                "SELECT proposals.*, schedules.part AS part
                 FROM schedules JOIN proposals_engaged_view AS proposals
                     ON proposals.id = schedules.proposal_id
                 WHERE schedules.status = 'scheduled' AND schedules.due_at <= ?1
                     AND proposals.publishing_at IS NULL
                     AND (proposals.status = 'queued'
                         OR (proposals.status = 'proposed' AND schedules.part <> 'comment'))
                 ORDER BY schedules.due_at, proposals.created_at
                 LIMIT 1",
                [now],
                |row| Ok((Proposal::from_row(row)?, row.get("part")?)),
            )
            .optional()
    }

    /// Records that Publora sent `schedule` (claimed, models::schedules) at `at`, as the post or
    /// comment `urn` on LinkedIn (none for a reaction): an engagement on the proposal's activity,
    /// what the schedule held, in place of any reaction before. The schedule is `done`, as that
    /// engagement, and the proposal published if that was all it had left ([`settle`]). True
    /// when it was new; false when the user made the same by hand meanwhile, which leaves the
    /// schedule `cancelled`.
    pub fn sent(&self, schedule: &Schedule, urn: Option<&str>, at: i64) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let activity_id: String = transaction.query_row(
            "SELECT activity_id FROM proposals WHERE id = ?1",
            [&schedule.proposal_id],
            |row| row.get(0),
        )?;
        let made = Made {
            activity_id,
            content: schedule.content.clone(),
            linkedin_urn: urn.map(str::to_string),
            source: Source::Schedule,
            made_at: at,
        };
        let recorded = engagements::record(&transaction, &made)?;
        let engagement_id = recorded.as_ref().map(|engagement| engagement.id.as_str());
        schedules::finish(&transaction, &schedule.id, engagement_id)?;
        settle(&transaction, &schedule.proposal_id, at)?;
        transaction.commit()?;
        Ok(recorded.is_some())
    }

    /// Records that Publora reacted at once to a settled post with `reaction` at `at`, as an
    /// engagement on its activity, in place of any reaction before; its status stays as it is.
    /// False for an unknown id, and when that reaction stood already.
    pub fn react(&self, id: &str, reaction: Reaction, at: i64) -> rusqlite::Result<bool> {
        self.engage(
            id,
            Engaged::through_publora(Content::Reaction { reaction }, None),
            at,
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1",
            params![id, at],
        )
    }

    /// Records that the user took back the reaction they gave a settled post: its engagement is
    /// marked undone. Its status stays as it is. False when none stood.
    pub fn unreact(&self, id: &str) -> rusqlite::Result<bool> {
        let connection = self.db.connection();
        let activity_id: Option<String> = connection
            .query_row(
                "SELECT activity_id FROM proposals WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(activity_id) = activity_id else {
            return Ok(false);
        };
        engagements::undo_reaction(&connection, &activity_id, now())
    }

    /// Records that Publora reposted a settled post at once at `at`, as the post `urn` on
    /// LinkedIn, as [`Self::react`] records a reaction. False when it was reposted already: a
    /// repost is made once.
    pub fn repost(&self, id: &str, urn: &str, at: i64) -> rusqlite::Result<bool> {
        self.engage(
            id,
            Engaged::through_publora(Content::Repost, Some(urn)),
            at,
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1",
            params![id, at],
        )
    }

    /// Fails the schedules still being sent when the app starts: it quit while sending them, so
    /// they may or may not be on LinkedIn. Sending one again could make it twice, so an approved
    /// proposal is marked failed too, for the user to check and retry; one still in review only
    /// loses what the app planned on its own, which the user can still approve. Returns how many
    /// schedules there were.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        let error = "the app quit while publishing it: check LinkedIn before you retry, it may be there already";
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        transaction.execute(
            "UPDATE proposals SET status = 'failed', error = ?1, updated_at = ?2
             WHERE status = 'queued'
                 AND id IN (SELECT proposal_id FROM schedules WHERE status = 'sending')",
            params![error, now()],
        )?;
        let failed = transaction.execute(
            "UPDATE schedules SET status = 'failed', error = ?1, updated_at = ?2
             WHERE status = 'sending'",
            params![error, now()],
        )?;
        transaction.commit()?;
        Ok(failed)
    }

    /// When the app last acted on LinkedIn for the user: published a comment, reacted to a post
    /// or reposted one, so the next action, whichever kind, keeps its gap after it
    /// (src/pacing.rs); `None` before the first. E.g. a comment published at 11:00 and a like at
    /// 11:15 → 11:15.
    pub fn last_acted(&self) -> rusqlite::Result<Option<i64>> {
        self.db
            .connection()
            .query_row(&format!("SELECT max(at) FROM ({MADE})"), [], |row| {
                row.get(0)
            })
    }

    /// When the latest part in the queue due on `day` is due, a comment, reaction or repost,
    /// approved or planned on its own, to space the next one that day after it; `None` when
    /// nothing is due that day. E.g. a comment due at 10:31 and a repost planned for 10:48 →
    /// 10:48.
    pub fn latest_due_on(&self, day: Day) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            &format!("SELECT max(at) FROM ({DUE}) WHERE at >= ?1 AND at < ?2"),
            params![day.start, day.end],
            |row| row.get(0),
        )
    }

    /// How many proposals of the lead `proposal_id` answers, other than it, go out on `day`:
    /// with a part due that day, or made that day, each counted once whatever its parts. What
    /// the most a lead gets a day (Settings) is held against when scheduling ([`Self::slots`]).
    ///
    /// For example, Jane's post A liked at 10:00 and commented at 10:40, and her post B due to be
    /// liked at 15:00, that day: 2.
    pub fn lead_used_on(&self, proposal_id: &str, day: Day) -> rusqlite::Result<u32> {
        self.db.connection().query_row(
            &format!(
                "SELECT count(DISTINCT parts.id) FROM ({DUE} UNION ALL {MADE}) AS parts
                 JOIN activities ON activities.id = parts.activity_id
                 WHERE activities.lead_id = ({LEAD_OF})
                     AND parts.id <> ?1 AND parts.at >= ?2 AND parts.at < ?3"
            ),
            params![proposal_id, day.start, day.end],
            |row| row.get(0),
        )
    }

    /// When the next `count` parts of `proposal_id` are due, in the order they go out, each in
    /// the paced queue after the one before, on the first day its lead is under `limit`
    /// (Settings; `None` for no limit; src/pacing.rs, `slot`). Its approval or the parts planned
    /// on its own take them, in that order.
    pub fn slots(
        &self,
        proposal_id: &str,
        count: usize,
        limit: Option<u32>,
        now: i64,
    ) -> rusqlite::Result<Vec<i64>> {
        let mut taken: Vec<i64> = Vec::new();
        for _ in 0..count {
            // The latest due that day: in the table, or among the parts just given a slot here,
            // which are not stored until the caller saves them.
            let latest_on = |day: Day| {
                let ours = taken
                    .iter()
                    .copied()
                    .filter(|at| (day.start..day.end).contains(at));
                Ok(self.latest_due_on(day)?.into_iter().chain(ours).max())
            };
            let used_on = |day: Day| self.lead_used_on(proposal_id, day);
            let at = pacing::slot(now, pacing::random(), &Local, limit, latest_on, used_on)?;
            taken.push(at);
        }
        Ok(taken)
    }

    /// Holds back to a later day the proposals whose lead had `limit` others go out on `today`
    /// (Settings): one with a part due by `now`, none of its parts made today, while `limit`
    /// other proposals of its lead had a part made today. Each of its parts still due before
    /// tomorrow moves by whole days to the same time on the first day after today, so it keeps
    /// its place in that day's queue. Returns how many were held. The publisher does this
    /// before it picks the next part, so the limit holds even for what was queued before it was
    /// set, or slid to today when the computer slept; "Post now" does not go through it.
    ///
    /// | due                 | Jane's others made today | limit | after                     |
    /// | ------------------- | ------------------------ | ----- | ------------------------- |
    /// | like 14:10 today    | 3                        | 3     | like 14:10 tomorrow       |
    /// | like 14:10 today    | 2                        | 3     | as it was: it goes today  |
    /// | like 9:05 yesterday | 3                        | 3     | like 9:05 tomorrow        |
    /// | its comment, today; its like made today | 3      | 3     | as it was: counted already |
    pub fn hold_back(&self, now: i64, limit: u32, today: Day) -> rusqlite::Result<usize> {
        let held: Vec<String> = {
            let connection = self.db.connection();
            let mut statement = connection.prepare(&format!(
                "SELECT DISTINCT due.id FROM ({DUE}) AS due
                 JOIN activities ON activities.id = due.activity_id
                 WHERE due.at <= ?1
                     AND NOT EXISTS (
                         SELECT 1 FROM schedules
                         WHERE schedules.proposal_id = due.id AND schedules.status = 'sending')
                     AND NOT EXISTS (
                         SELECT 1 FROM ({MADE}) AS own
                         WHERE own.id = due.id AND own.at >= ?2 AND own.at < ?3)
                     AND (SELECT count(DISTINCT made.id) FROM ({MADE}) AS made
                          JOIN activities AS theirs ON theirs.id = made.activity_id
                          WHERE theirs.lead_id = activities.lead_id AND made.id <> due.id
                              AND made.at >= ?2 AND made.at < ?3) >= ?4"
            ))?;
            let rows = statement.query_map(params![now, today.start, today.end, limit], |row| {
                row.get(0)
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let connection = self.db.connection();
        for id in &held {
            // E.g. due at 9:05 yesterday, with today ending at midnight: moved by
            // ceil((midnight - 9:05 yesterday) / a day) = 2 days, to 9:05 tomorrow.
            connection.execute(
                "UPDATE schedules
                 SET due_at = due_at + (?2 - due_at + ?3 - 1) / ?3 * ?3, updated_at = ?4
                 WHERE proposal_id = ?1 AND status = 'scheduled' AND due_at < ?2",
                params![id, today.end, DAY, now],
            )?;
        }
        Ok(held.len())
    }

    /// Plans a post's reaction or repost for `at`, which the publisher will make on its own while
    /// the post waits in review. False, planning nothing, unless the proposal answers a post,
    /// waits for the user and will do that part.
    ///
    /// | part     | plans when the post…                      |
    /// | -------- | ----------------------------------------- |
    /// | reaction | will get one                              |
    /// | repost   | will be reposted, and is not yet          |
    /// | comment  | never: a comment waits for the user       |
    pub fn plan(&self, id: &str, part: Part, at: i64) -> rusqlite::Result<bool> {
        let connection = self.db.connection();
        let plan: Option<(Option<Reaction>, bool)> = connection
            .query_row(
                "SELECT planned_reaction, planned_repost AND reposted_at IS NULL
                 FROM proposals_engaged_view
                 WHERE id = ?1 AND kind = 'comment' AND status = 'proposed'",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((reaction, repost)) = plan else {
            return Ok(false);
        };
        let content = match part {
            Part::Reaction => reaction.map(|reaction| Content::Reaction { reaction }),
            Part::Repost => repost.then_some(Content::Repost),
            Part::Comment => None,
        };
        let Some(content) = content else {
            return Ok(false);
        };
        schedules::schedule(&connection, id, &content, at)
    }

    /// Drops every reaction or repost the app planned on its own for posts still in review, when
    /// the user turns that kind off in Settings: their schedules are cancelled. What they
    /// approved stays scheduled. Returns how many were dropped.
    pub fn unplan_all(&self, part: Part) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE schedules SET status = 'cancelled', updated_at = ?2
             WHERE part = ?1 AND status = 'scheduled'
                 AND proposal_id IN (SELECT id FROM proposals WHERE status = 'proposed')",
            params![part, now()],
        )
    }

    /// Records a part made on the proposal's activity at `at`, all in one transaction: runs `sql`
    /// on the proposal (what making it changes there), records `made` as an engagement
    /// (models::engagements, `record`), cancels that part's schedule still waiting, so it never
    /// goes out twice, then settles the proposal. True when it recorded something new. False,
    /// changing nothing, when `sql` matched no row: an unknown id, or a proposal its WHERE
    /// refuses (a reaction on a reply). Also how hand.rs records what the user made.
    pub(super) fn engage(
        &self,
        id: &str,
        made: Engaged,
        at: i64,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        // Dropping the transaction without committing rolls it back.
        if transaction.execute(sql, params)? == 0 {
            return Ok(false);
        }
        let activity_id: String = transaction.query_row(
            "SELECT activity_id FROM proposals WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;
        let part = made.content.part();
        let recorded = engagements::record(
            &transaction,
            &Made {
                activity_id,
                content: made.content,
                linkedin_urn: made.linkedin_urn,
                source: made.source,
                made_at: at,
            },
        )?;
        schedules::cancel_waiting(&transaction, id, Some(part))?;
        settle(&transaction, id, at)?;
        transaction.commit()?;
        Ok(recorded.is_some())
    }
}

/// A part made on a proposal's activity, as [`Proposals::engage`] records it: what it is, as
/// which post or comment on LinkedIn when known, and who made it.
pub(super) struct Engaged {
    pub content: Content,
    pub linkedin_urn: Option<String>,
    pub source: Source,
}

impl Engaged {
    /// Made by the app through Publora, as `urn` (none for a reaction).
    fn through_publora(content: Content, urn: Option<&str>) -> Self {
        Self {
            content,
            linkedin_urn: urn.map(str::to_string),
            source: Source::Schedule,
        }
    }
}

/// Publishes a proposal whose every part is done, at `at`: nothing is due or being sent, the
/// reaction it will give is given, the repost it will make is made, and its comment, if any, is
/// out. In review, that means it has no comment to approve, or the user commented by hand, and
/// everything else was made, on its own or by hand. Nothing changes for one with something left,
/// or that is neither in review nor approved.
///
/// | status     | reaction           | repost         | comment              | after       |
/// | ---------- | ------------------ | -------------- | -------------------- | ----------- |
/// | `queued`   | given              | made, or none  | published, or none   | `published` |
/// | `queued`   | given              | due            | published            | `queued`    |
/// | `proposed` | given on its own   | none           | none (no choices)    | `published` |
/// | `proposed` | given on its own   | none           | three choices        | `proposed`  |
/// | `proposed` | given by hand      | none           | commented by hand    | `published` |
/// | `proposed` | like given, celebrate planned | none | none               | `proposed`  |
/// | `declined` | any                | any            | any                  | `declined`  |
///
/// What was made is read from its engagements, through the view `proposals_engaged_view`.
pub(super) fn settle(connection: &Connection, id: &str, at: i64) -> rusqlite::Result<()> {
    connection.execute(
        "UPDATE proposals SET status = 'published', updated_at = ?2
         WHERE id = ?1 AND id IN (
             SELECT id FROM proposals_engaged_view AS engaged
             WHERE status IN ('proposed', 'queued') AND publishing_at IS NULL
                 AND reaction_due_at IS NULL AND repost_due_at IS NULL
                 AND (planned_reaction IS NULL OR reaction IS planned_reaction)
                 AND (planned_repost = 0 OR reposted_at IS NOT NULL)
                 AND (published_at IS NOT NULL OR CASE status
                     WHEN 'queued' THEN text IS NULL
                     ELSE NOT EXISTS (SELECT 1 FROM choices WHERE proposal_id = engaged.id)
                 END))",
        params![id, at],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::DAY;
    use crate::db::Database;
    use crate::models::proposals::fixtures::{comment_at, get, in_review};
    use crate::models::proposals::{Action, Approval, Part, Reaction, Status};
    use crate::pacing::Day;

    // A day holding every time.
    const EVER: Day = Day {
        start: i64::MIN,
        end: i64::MAX,
    };

    // Sends one part of a proposal as the publisher does (src/publisher.rs): claims its
    // schedule, then records it sent at `at`, as Publora made it as `urn`. Whether it was new.
    fn send(db: &Database, id: &str, part: Part, urn: Option<&str>, at: i64) -> bool {
        let schedule = db.schedules().claim(id, part).unwrap().unwrap();
        db.proposals().sent(&schedule, urn, at).unwrap()
    }

    #[test]
    fn makes_a_reaction_on_its_own_and_publishes_a_post_with_nothing_else_left() {
        let db = Database::open_in_memory().unwrap();
        let like = in_review(&db, Reaction::Like, Action::None);

        assert!(db.proposals().plan(&like, Part::Reaction, 5_000).unwrap());
        // Paced with the queue, and due only once its time comes.
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), Some(5_000));
        assert_eq!(db.proposals().next_due(4_999).unwrap(), None);
        let (due, part) = db.proposals().next_due(5_000).unwrap().unwrap();
        assert_eq!((due.id.as_str(), part), (like.as_str(), Part::Reaction));

        assert!(send(&db, &like, Part::Reaction, None, 5_100));

        let liked = get(&db, &like);
        assert_eq!(liked.status, Status::Published);
        assert_eq!(liked.reaction_due_at, None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(5_100));
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);
    }

    #[test]
    fn a_reaction_made_on_its_own_leaves_a_comment_waiting_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Insightful, Action::Comment);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();

        send(&db, &id, Part::Reaction, None, 5_000);

        let reacted = get(&db, &id);
        assert_eq!(reacted.status, Status::Proposed);
        assert_eq!(reacted.reaction, Some(Reaction::Insightful));
        // A comment is never planned on its own.
        assert!(!db.proposals().plan(&id, Part::Comment, 6_000).unwrap());
    }

    #[test]
    fn plans_a_repost_only_for_a_post_that_will_be_reposted() {
        let db = Database::open_in_memory().unwrap();
        let like = in_review(&db, Reaction::Like, Action::None);
        let repost = in_review(&db, Reaction::Like, Action::Repost);

        assert!(!db.proposals().plan(&like, Part::Repost, 5_000).unwrap());
        assert!(db.proposals().plan(&repost, Part::Repost, 5_000).unwrap());

        // Turning auto-reposting off drops it.
        assert_eq!(db.proposals().unplan_all(Part::Repost).unwrap(), 1);
        assert_eq!(get(&db, &repost).repost_due_at, None);
    }

    #[test]
    fn turning_a_kind_off_keeps_what_the_user_approved() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        let reaction = Approval {
            comment: None,
            reaction_at: Some(5_000),
            repost_at: None,
        };
        db.proposals().approve(&id, &reaction).unwrap();

        assert_eq!(db.proposals().unplan_all(Part::Reaction).unwrap(), 0);

        assert_eq!(get(&db, &id).reaction_due_at, Some(5_000));
    }

    // What the publisher does when Publora refuses a part planned on its own (src/publisher.rs).
    #[test]
    fn drops_a_part_the_app_could_not_make_on_its_own() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();
        let claimed = db.schedules().claim(&id, Part::Reaction).unwrap().unwrap();

        assert!(db.schedules().fail(&claimed.id, "Publora is down").unwrap());

        let dropped = get(&db, &id);
        assert_eq!(dropped.status, Status::Proposed);
        assert_eq!(dropped.reaction_due_at, None);
        // It can be scheduled again, e.g. once approved.
        assert!(db.proposals().plan(&id, Part::Reaction, 6_000).unwrap());
    }

    #[test]
    fn knows_when_the_queue_ends_each_day() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), None);
        let id = in_review(&db, Reaction::Like, Action::Comment);

        db.proposals()
            .approve(&id, &comment_at("a", 7_000))
            .unwrap();
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), Some(7_000));

        // A repost planned on its own after it counts too.
        let repost = in_review(&db, Reaction::Like, Action::Repost);
        db.proposals().plan(&repost, Part::Repost, 8_000).unwrap();
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), Some(8_000));
        // Only what is due that day: a day ending at 8,000 ends before the repost.
        let before = Day {
            start: 0,
            end: 8_000,
        };
        assert_eq!(db.proposals().latest_due_on(before).unwrap(), Some(7_000));
    }

    #[test]
    fn counts_a_leads_other_proposals_going_out_that_day_once_each() {
        let db = Database::open_in_memory().unwrap();
        let (first, second, asked) = same_lead(&db);
        // The first: liked at 1,000, and its comment due at 2,000. The second: like due at 3,000.
        db.proposals()
            .approve(&first, &comment_at("a", 2_000))
            .unwrap();
        db.proposals().react(&first, Reaction::Like, 1_000).unwrap();
        db.proposals().plan(&second, Part::Reaction, 3_000).unwrap();

        let used = |start, end| {
            db.proposals()
                .lead_used_on(&asked, Day { start, end })
                .unwrap()
        };
        assert_eq!(used(0, 10_000), 2);
        assert_eq!(used(2_500, 10_000), 1);
        assert_eq!(used(5_000, 10_000), 0);
        // Not counting itself, nor another lead's.
        db.proposals().plan(&asked, Part::Reaction, 4_000).unwrap();
        let other = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&other, Part::Reaction, 4_000).unwrap();
        assert_eq!(used(0, 10_000), 2);
    }

    #[test]
    fn holds_a_lead_at_their_limit_back_to_the_same_time_the_next_day() {
        let db = Database::open_in_memory().unwrap();
        let (first, second, third) = same_lead(&db);
        let today = Day {
            start: 10 * DAY,
            end: 11 * DAY,
        };
        let noon = 10 * DAY + DAY / 2;
        // Two of the lead's posts were liked this morning; the third is due at noon.
        for id in [&first, &second] {
            db.proposals()
                .react(id, Reaction::Like, noon - 1_000)
                .unwrap();
        }
        db.proposals().plan(&third, Part::Reaction, noon).unwrap();

        // Under a limit of 3, it goes; at 2, it is held to noon tomorrow.
        assert_eq!(db.proposals().hold_back(noon, 3, today).unwrap(), 0);
        assert_eq!(db.proposals().hold_back(noon, 2, today).unwrap(), 1);
        assert_eq!(get(&db, &third).reaction_due_at, Some(noon + DAY));
        assert_eq!(db.proposals().next_due(noon).unwrap(), None);
        // Yesterday's, overdue, moves to tomorrow too, not to today.
        db.proposals().unplan_all(Part::Reaction).unwrap();
        db.proposals()
            .plan(&third, Part::Reaction, noon - DAY)
            .unwrap();
        db.proposals().hold_back(noon, 2, today).unwrap();
        assert_eq!(get(&db, &third).reaction_due_at, Some(noon + DAY));
    }

    #[test]
    fn lets_a_proposal_already_counted_today_finish() {
        let db = Database::open_in_memory().unwrap();
        let (first, second, _) = same_lead(&db);
        let today = Day {
            start: 10 * DAY,
            end: 11 * DAY,
        };
        let noon = 10 * DAY + DAY / 2;
        db.proposals()
            .approve(&first, &comment_at("a", noon))
            .unwrap();
        db.proposals()
            .react(&first, Reaction::Like, noon - 2_000)
            .unwrap();
        db.proposals()
            .react(&second, Reaction::Like, noon - 1_000)
            .unwrap();

        // The first's like went out today, so its comment does not count again.
        assert_eq!(db.proposals().hold_back(noon, 1, today).unwrap(), 0);
    }

    // Three posts in review of one lead, each to be liked.
    fn same_lead(db: &Database) -> (String, String, String) {
        let ids: Vec<String> = (0..3)
            .map(|_| in_review(db, Reaction::Like, Action::None))
            .collect();
        let lead: String = db
            .connection()
            .query_row(
                "SELECT activities.lead_id FROM proposals
                 JOIN activities ON activities.id = proposals.activity_id WHERE proposals.id = ?1",
                [ids.first().unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        db.connection()
            .execute(
                "UPDATE activities SET lead_id = ?1
                 WHERE id IN (SELECT activity_id FROM proposals)",
                [&lead],
            )
            .unwrap();
        let mut ids = ids.into_iter();
        (
            ids.next().unwrap(),
            ids.next().unwrap(),
            ids.next().unwrap(),
        )
    }

    #[test]
    fn makes_each_approved_part_once_it_is_due_then_publishes_the_proposal() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals().plan_repost(&id, true).unwrap();
        let approval = Approval {
            comment: Some(("a".to_string(), 9_000)),
            reaction_at: Some(7_000),
            repost_at: Some(8_000),
        };
        db.proposals().approve(&id, &approval).unwrap();
        let due = |now| {
            db.proposals()
                .next_due(now)
                .unwrap()
                .map(|(proposal, part)| (proposal.id, part))
        };

        assert_eq!(due(6_999), None);
        assert_eq!(due(7_000), Some((id.clone(), Part::Reaction)));

        // Claimed by one sender: the other cannot claim it, and nothing of it is next.
        assert!(!db.schedules().sending().unwrap());
        let reaction = db.schedules().claim(&id, Part::Reaction).unwrap().unwrap();
        assert!(db.schedules().sending().unwrap());
        assert_eq!(db.schedules().claim(&id, Part::Reaction).unwrap(), None);
        assert_eq!(due(9_000), None);

        db.proposals().sent(&reaction, None, 7_100).unwrap();
        assert_eq!(get(&db, &id).status, Status::Queued);
        assert_eq!(due(9_000), Some((id.clone(), Part::Repost)));

        send(&db, &id, Part::Repost, Some("urn:li:share:9"), 8_000);
        assert_eq!(due(9_000), Some((id.clone(), Part::Comment)));

        let urn = "urn:li:comment:(urn:li:activity:1,2)";
        assert!(send(&db, &id, Part::Comment, Some(urn), 9_100));

        let published = get(&db, &id);
        assert_eq!(published.status, Status::Published);
        assert!(published.pending().is_empty());
        assert!(!db.schedules().sending().unwrap());
        assert_eq!(published.text.as_deref(), Some("a"));
        assert_eq!(published.linkedin_urn.as_deref(), Some(urn));
        assert_eq!(due(20_000), None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(9_100));
        // Each schedule is done, as the engagement it made.
        let schedules = db.schedules().for_proposal(&id).unwrap();
        assert!(
            schedules
                .iter()
                .all(|schedule| schedule.engagement_id.is_some())
        );
    }

    // The user commented by hand while Publora was sending the same: Publora's is on LinkedIn
    // too, but the schedule points at no engagement of its own.
    #[test]
    fn cancels_a_schedule_whose_part_was_recorded_meanwhile() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();
        let claimed = db.schedules().claim(&id, Part::Reaction).unwrap().unwrap();
        db.proposals().react(&id, Reaction::Like, 5_050).unwrap();

        assert!(!db.proposals().sent(&claimed, None, 5_100).unwrap());

        let schedule = db.schedules().for_proposal(&id).unwrap().remove(0);
        assert_eq!(schedule.status, crate::models::schedules::Status::Cancelled);
    }

    #[test]
    fn a_reaction_or_repost_on_a_settled_post_leaves_it_settled() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals().decline(&id).unwrap();

        assert!(db.proposals().react(&id, Reaction::Like, 5_000).unwrap());
        let liked = get(&db, &id);
        assert_eq!(liked.status, Status::Declined);
        assert_eq!(liked.reaction, Some(Reaction::Like));
        assert_eq!(liked.reacted_at, Some(5_000));

        // Changed, then taken back.
        db.proposals()
            .react(&id, Reaction::Insightful, 6_000)
            .unwrap();
        assert_eq!(get(&db, &id).reaction, Some(Reaction::Insightful));
        assert!(db.proposals().unreact(&id).unwrap());
        assert!(!db.proposals().unreact(&id).unwrap());
        assert_eq!(get(&db, &id).reaction, None);

        // Reposted once.
        assert!(db.proposals().repost(&id, "urn:li:share:9", 7_000).unwrap());
        assert!(!db.proposals().repost(&id, "urn:li:share:9", 8_000).unwrap());
        let reposted = get(&db, &id);
        assert_eq!(reposted.status, Status::Declined);
        assert_eq!(reposted.reposted_at, Some(7_000));
    }

    #[test]
    fn fails_an_approved_part_cut_short_mid_send_rather_than_sending_it_again() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals()
            .approve(&id, &comment_at("a", 7_000))
            .unwrap();
        db.schedules().claim(&id, Part::Comment).unwrap().unwrap();
        // A reaction the app was making on its own for a post still in review.
        let like = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&like, Part::Reaction, 7_000).unwrap();
        db.schedules()
            .claim(&like, Part::Reaction)
            .unwrap()
            .unwrap();

        assert_eq!(db.proposals().fail_interrupted().unwrap(), 2);

        let failed = get(&db, &id);
        assert_eq!(failed.status, Status::Failed);
        assert!(failed.error.unwrap().contains("check LinkedIn"));
        assert!(!db.schedules().sending().unwrap());
        // Retried by the user, it is queued again and its comment can be claimed afresh.
        assert!(db.proposals().retry(&id).unwrap());
        assert_eq!(get(&db, &id).status, Status::Queued);
        assert!(db.schedules().claim(&id, Part::Comment).unwrap().is_some());
        // The one in review stays there, its plan dropped, for the user to approve.
        let dropped = get(&db, &like);
        assert_eq!(dropped.status, Status::Proposed);
        assert_eq!(dropped.reaction_due_at, None);
    }
}
