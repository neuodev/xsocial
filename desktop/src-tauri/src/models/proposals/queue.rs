//! The paced queue the publisher works through (src/publisher.rs): every schedule waiting, of
//! every proposal, the ones the user chose to send and the ones the app makes on its own
//! (Settings), one at a time, a gap apart (src/pacing.rs). The schedules themselves are in
//! models::schedules; this paces them by lead and by day, which takes the proposals and
//! activities they belong to.
//!
//! A part goes out in four steps:
//!
//! 1. [`Proposals::next_due`] picks the part due earliest, e.g. a like due at 10:14.
//! 2. `claim` (models::schedules) marks its schedule `sending`, so two senders cannot both send
//!    it.
//! 3. Publora makes it on LinkedIn.
//! 4. [`Proposals::sent`] records it as an engagement on the activity (source `schedule`) and
//!    marks the schedule `done`. If Publora refused it, `fail` (models::schedules) marks the
//!    schedule failed, with why.

use chrono::Local;
use rusqlite::{OptionalExtension, params};

use super::{Action, Part, Proposal, Proposals, Reaction};
use crate::models::engagements::{self, Content, Made, Source};
use crate::models::schedules::{self, Schedule};
use crate::pacing::{self, Day};

/// A day in milliseconds, which [`Proposals::hold_back`] moves a part by.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// Every part still to go out, one row each, as `(id, activity_id, at)`: its proposal, the
/// activity it answers, and when it is due: its schedules waiting or being sent.
const DUE: &str = "SELECT proposals.id, proposals.activity_id, schedules.due_at AS at
     FROM schedules JOIN proposals ON proposals.id = schedules.proposal_id
     WHERE schedules.status IN ('scheduled', 'sending')";

/// Every part made on LinkedIn on a proposal's activity, one row each, as [`DUE`] lists them,
/// `at` when it was made: its engagements, a reaction taken back since included (it was made).
const MADE: &str = "SELECT proposals.id, proposals.activity_id, engagements.made_at AS at
     FROM engagements JOIN proposals ON proposals.activity_id = engagements.activity_id";

/// The lead of the proposal whose id is `?1`.
const LEAD_OF: &str = "SELECT activities.lead_id FROM proposals AS asked
     JOIN activities ON activities.id = asked.activity_id WHERE asked.id = ?1";

impl Proposals<'_> {
    /// The part to make next and its proposal: the one whose schedule is due earliest, if it is
    /// due by `now`; `None` when nothing is due yet. A proposal with a part being sent is skipped,
    /// so its parts go out one after the other. Its choices are not read: the publisher only
    /// needs what the schedule sends.
    ///
    /// | due                                  | now   | next        |
    /// | ------------------------------------ | ----- | ----------- |
    /// | like 12:20, comment 12:55            | 12:30 | the like    |
    /// | like 12:20, comment 12:55            | 12:10 | nothing     |
    /// | like 12:20 (sending), comment 12:15  | 12:30 | nothing     |
    pub fn next_due(&self, now: i64) -> rusqlite::Result<Option<(Proposal, Part)>> {
        self.db
            .connection()
            .query_row(
                "SELECT proposals.*, schedules.part AS part
                 FROM schedules JOIN proposals ON proposals.id = schedules.proposal_id
                 WHERE schedules.status = 'scheduled' AND schedules.due_at <= ?1
                     AND NOT EXISTS (
                         SELECT 1 FROM schedules AS busy
                         WHERE busy.proposal_id = schedules.proposal_id
                             AND busy.status = 'sending')
                 ORDER BY schedules.due_at, proposals.created_at
                 LIMIT 1",
                [now],
                |row| Ok((Proposal::from_row(row)?, row.get("part")?)),
            )
            .optional()
    }

    /// Records that Publora sent `schedule` (claimed, models::schedules) at `at`, as the post or
    /// comment `urn` on LinkedIn (none for a reaction): an engagement on the activity, what the
    /// schedule held, in place of any reaction before. The schedule is `done`, as that
    /// engagement. True when it was new; false when the user made the same by hand meanwhile,
    /// which leaves the schedule `cancelled`.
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
        transaction.commit()?;
        Ok(recorded.is_some())
    }

    /// When the app last acted on LinkedIn for the user, or the user did by hand: a comment, a
    /// reaction or a repost, so the next action, whichever kind, keeps its gap after it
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
    /// chosen by the user or planned on its own, to space the next one that day after it; `None`
    /// when nothing is due that day. E.g. a comment due at 10:31 and a repost planned for 10:48 →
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
    /// (Settings; `None` for no limit; src/pacing.rs, `slot`). The engagement the user schedules,
    /// or the parts planned on its own, take them, in that order.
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
    /// other proposals of its lead had a part made today. Each of its schedules still due before
    /// tomorrow moves by whole days to the same time on the first day after today, so it keeps
    /// its place in that day's queue. Returns how many were held. The publisher does this
    /// before it picks the next part, so the limit holds even for what was scheduled before it
    /// was set, or slid to today when the computer slept; "Post now" does not go through it.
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

    /// Schedules for `at` a post's reaction or repost the app makes on its own (Settings), as
    /// Claude suggests it: the suggested reaction, or the repost when it suggests one. False,
    /// scheduling nothing, unless the proposal is a written post suggesting that part, not made
    /// yet nor scheduled already.
    ///
    /// | part     | schedules when the post…                         |
    /// | -------- | ------------------------------------------------ |
    /// | reaction | has a suggestion (every post written since)      |
    /// | repost   | is suggested for a repost, and not reposted yet  |
    /// | comment  | never: a comment waits for the user              |
    pub fn plan(&self, id: &str, part: Part, at: i64) -> rusqlite::Result<bool> {
        let connection = self.db.connection();
        let suggested: Option<(Option<Reaction>, Option<Action>, bool)> = connection
            .query_row(
                "SELECT suggested_reaction, suggested_action,
                     EXISTS (SELECT 1 FROM engagements
                             WHERE engagements.activity_id = proposals.activity_id
                                 AND engagements.part = 'repost')
                 FROM proposals WHERE id = ?1 AND kind = 'comment' AND status = 'written'",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((reaction, action, reposted)) = suggested else {
            return Ok(false);
        };
        let content = match part {
            Part::Reaction => reaction.map(|reaction| Content::Reaction { reaction }),
            Part::Repost => {
                (action == Some(Action::Repost) && !reposted).then_some(Content::Repost)
            }
            Part::Comment => None,
        };
        let Some(content) = content else {
            return Ok(false);
        };
        schedules::schedule(&connection, id, &content, at)
    }
}

#[cfg(test)]
mod tests {
    use super::DAY;
    use crate::db::Database;
    use crate::models::engagements::{Content, Made, Source};
    use crate::models::proposals::fixtures::{get, written_post};
    use crate::models::proposals::{Action, Part, Reaction};
    use crate::models::schedules::Status;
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

    // Records that a proposal's post was liked at `at`, by hand.
    fn liked(db: &Database, id: &str, at: i64) {
        let made = Made {
            activity_id: get(db, id).activity_id,
            content: Content::Reaction {
                reaction: Reaction::Like,
            },
            linkedin_urn: None,
            source: Source::Extension,
            made_at: at,
        };
        db.engagements().record(&made).unwrap();
    }

    #[test]
    fn makes_a_reaction_on_its_own_once_due() {
        let db = Database::open_in_memory().unwrap();
        let like = written_post(&db, Reaction::Like, Action::None);

        assert!(db.proposals().plan(&like, Part::Reaction, 5_000).unwrap());
        // Paced with the queue, and due only once its time comes.
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), Some(5_000));
        assert_eq!(db.proposals().next_due(4_999).unwrap(), None);
        let (due, part) = db.proposals().next_due(5_000).unwrap().unwrap();
        assert_eq!((due.id.as_str(), part), (like.as_str(), Part::Reaction));

        assert!(send(&db, &like, Part::Reaction, None, 5_100));

        assert_eq!(db.proposals().last_acted().unwrap(), Some(5_100));
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);
        let activity = get(&db, &like).activity_id;
        assert_eq!(db.engagements().for_activity(&activity).unwrap().len(), 1);
    }

    #[test]
    fn plans_on_its_own_only_what_claude_suggests() {
        let db = Database::open_in_memory().unwrap();
        let like = written_post(&db, Reaction::Like, Action::None);
        let repost = written_post(&db, Reaction::Like, Action::Repost);

        assert!(!db.proposals().plan(&like, Part::Repost, 5_000).unwrap());
        assert!(db.proposals().plan(&repost, Part::Repost, 5_000).unwrap());
        // Scheduled already: it keeps its time.
        assert!(!db.proposals().plan(&repost, Part::Repost, 6_000).unwrap());
        // A comment is never made on its own.
        assert!(!db.proposals().plan(&like, Part::Comment, 5_000).unwrap());
    }

    #[test]
    fn knows_when_the_queue_ends_each_day() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), None);
        let id = written_post(&db, Reaction::Like, Action::Comment);
        let comment = Content::Comment {
            text: "a".to_string(),
        };

        db.schedules().add(&id, &comment, 7_000).unwrap();
        assert_eq!(db.proposals().latest_due_on(EVER).unwrap(), Some(7_000));

        // A repost planned on its own after it counts too.
        let repost = written_post(&db, Reaction::Like, Action::Repost);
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
        let comment = Content::Comment {
            text: "a".to_string(),
        };
        db.schedules().add(&first, &comment, 2_000).unwrap();
        liked(&db, &first, 1_000);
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
        let other = written_post(&db, Reaction::Like, Action::None);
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
        liked(&db, &first, noon - 1_000);
        liked(&db, &second, noon - 1_000);
        db.proposals().plan(&third, Part::Reaction, noon).unwrap();
        let due_at = || db.schedules().for_proposal(&third).unwrap()[0].due_at;

        // Under a limit of 3, it goes; at 2, it is held to noon tomorrow.
        assert_eq!(db.proposals().hold_back(noon, 3, today).unwrap(), 0);
        assert_eq!(db.proposals().hold_back(noon, 2, today).unwrap(), 1);
        assert_eq!(due_at(), noon + DAY);
        assert_eq!(db.proposals().next_due(noon).unwrap(), None);
    }

    #[test]
    fn moves_an_overdue_part_to_tomorrow_not_today() {
        let db = Database::open_in_memory().unwrap();
        let (first, second, third) = same_lead(&db);
        let today = Day {
            start: 10 * DAY,
            end: 11 * DAY,
        };
        let noon = 10 * DAY + DAY / 2;
        liked(&db, &first, noon - 1_000);
        liked(&db, &second, noon - 1_000);
        db.proposals()
            .plan(&third, Part::Reaction, noon - DAY)
            .unwrap();

        db.proposals().hold_back(noon, 2, today).unwrap();

        assert_eq!(
            db.schedules().for_proposal(&third).unwrap()[0].due_at,
            noon + DAY
        );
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
        let comment = Content::Comment {
            text: "a".to_string(),
        };
        db.schedules().add(&first, &comment, noon).unwrap();
        liked(&db, &first, noon - 2_000);
        liked(&db, &second, noon - 1_000);

        // The first's like went out today, so its comment does not count again.
        assert_eq!(db.proposals().hold_back(noon, 1, today).unwrap(), 0);
    }

    // Three written posts of one lead, each suggested a like.
    fn same_lead(db: &Database) -> (String, String, String) {
        let ids: Vec<String> = (0..3)
            .map(|_| written_post(db, Reaction::Like, Action::None))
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
    fn sends_each_part_once_due_one_at_a_time() {
        let db = Database::open_in_memory().unwrap();
        let id = written_post(&db, Reaction::Like, Action::Comment);
        let parts = [
            (
                Content::Reaction {
                    reaction: Reaction::Like,
                },
                7_000,
            ),
            (Content::Repost, 8_000),
            (
                Content::Comment {
                    text: "a".to_string(),
                },
                9_000,
            ),
        ];
        db.schedules().add_all(&id, &parts).unwrap();
        let due = |now| {
            db.proposals()
                .next_due(now)
                .unwrap()
                .map(|(proposal, part)| (proposal.id, part))
        };

        assert_eq!(due(6_999), None);
        assert_eq!(due(7_000), Some((id.clone(), Part::Reaction)));

        // Claimed by one sender: nothing else of it is next until it is recorded.
        let reaction = db.schedules().claim(&id, Part::Reaction).unwrap().unwrap();
        assert_eq!(due(9_000), None);
        db.proposals().sent(&reaction, None, 7_100).unwrap();
        assert_eq!(due(9_000), Some((id.clone(), Part::Repost)));

        send(&db, &id, Part::Repost, Some("urn:li:share:9"), 8_000);
        let urn = "urn:li:comment:(urn:li:activity:1,2)";
        assert!(send(&db, &id, Part::Comment, Some(urn), 9_100));

        assert_eq!(due(20_000), None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(9_100));
        let schedules = db.schedules().for_proposal(&id).unwrap();
        assert!(
            schedules
                .iter()
                .all(|schedule| schedule.status == Status::Done)
        );
    }

    // The user liked it by hand while Publora was liking it too: the schedule points at no
    // engagement of its own.
    #[test]
    fn cancels_a_schedule_whose_part_was_recorded_meanwhile() {
        let db = Database::open_in_memory().unwrap();
        let id = written_post(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();
        let claimed = db.schedules().claim(&id, Part::Reaction).unwrap().unwrap();
        liked(&db, &id, 5_050);

        assert!(!db.proposals().sent(&claimed, None, 5_100).unwrap());

        let schedule = db.schedules().for_proposal(&id).unwrap().remove(0);
        assert_eq!(schedule.status, Status::Cancelled);
    }
}
