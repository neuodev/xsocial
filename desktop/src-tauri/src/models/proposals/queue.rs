//! The paced queue the publisher works through (src/publisher.rs): every part due, of every
//! proposal, approved or planned on its own (Settings), one at a time, a gap apart
//! (src/pacing.rs).
//!
//! A part goes out in four steps:
//!
//! 1. [`Proposals::next_due`] picks the part due earliest, e.g. a like due at 10:14.
//! 2. [`Proposals::claim`] holds its proposal, so two senders cannot both send it.
//! 3. Publora makes it on LinkedIn.
//! 4. [`Proposals::react`], [`Proposals::repost`] or [`Proposals::publish`] records it, which
//!    clears its due time, releases the claim and publishes the proposal once nothing is left
//!    ([`settle`]). If Publora refused it, `fail` (write.rs) marks an approved proposal failed,
//!    and [`Proposals::unplan`] drops a part planned on its own.

use rusqlite::{Connection, OptionalExtension, params};

use super::{Part, Proposal, Proposals, Reaction};
use crate::db::now;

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
                "SELECT * FROM (
                     SELECT *, 'reaction' AS part, reaction_due_at AS due FROM proposals
                     WHERE status IN ('proposed', 'queued') AND reaction_due_at IS NOT NULL
                     UNION ALL
                     SELECT *, 'repost', repost_due_at FROM proposals
                     WHERE status IN ('proposed', 'queued') AND repost_due_at IS NOT NULL
                     UNION ALL
                     SELECT *, 'comment', scheduled_at FROM proposals
                     WHERE status = 'queued' AND text IS NOT NULL AND published_at IS NULL
                 )
                 WHERE due <= ?1 AND publishing_at IS NULL
                 ORDER BY due, created_at
                 LIMIT 1",
                [now],
                |row| Ok((Proposal::from_row(row)?, row.get("part")?)),
            )
            .optional()
    }

    /// Claims a proposal to send one of its parts to Publora, at `at`. True for the one caller
    /// that got it; false when it is neither approved nor in review, or another sender (the
    /// background publisher, or "Post now") already holds it. One UPDATE, so two senders cannot
    /// both get it: the second finds `publishing_at` set and changes nothing.
    pub fn claim(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET publishing_at = ?2, updated_at = ?2
             WHERE id = ?1 AND status IN ('proposed', 'queued') AND publishing_at IS NULL",
            params![id, at],
        )?;
        Ok(changed == 1)
    }

    /// Records that the post was reacted to with `reaction` at `at`, in place of any reaction
    /// before: the reaction is no longer due, the claim is released, and the proposal is
    /// published if that was all it had left ([`settle`]). Also how a reaction given at once to a
    /// settled post is recorded, which leaves its status as it is. False for an unknown id.
    pub fn react(&self, id: &str, reaction: Reaction, at: i64) -> rusqlite::Result<bool> {
        self.record(
            id,
            at,
            "UPDATE proposals
             SET reaction = ?2, reacted_at = ?3, reaction_due_at = NULL, publishing_at = NULL,
                 updated_at = ?3
             WHERE id = ?1",
            params![id, reaction, at],
        )
    }

    /// Records that the user took back the reaction they gave a settled post. Its status stays as
    /// it is. False when it had none.
    pub fn unreact(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET reaction = NULL, reacted_at = NULL, updated_at = ?2
             WHERE id = ?1 AND reaction IS NOT NULL",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Records that the post was reposted at `at`, as the post `urn` on LinkedIn, as
    /// [`Self::react`] records a reaction. False when it was reposted already: a repost is made
    /// once.
    pub fn repost(&self, id: &str, urn: &str, at: i64) -> rusqlite::Result<bool> {
        self.record(
            id,
            at,
            "UPDATE proposals
             SET reposted_at = ?2, repost_urn = ?3, repost_due_at = NULL, publishing_at = NULL,
                 updated_at = ?2
             WHERE id = ?1 AND reposted_at IS NULL",
            params![id, at, urn],
        )
    }

    /// Records that a queued proposal's comment was published on LinkedIn, as the comment
    /// `linkedin_urn`, at `at`, as [`Self::react`] records a reaction. False when it is not
    /// queued.
    pub fn publish(&self, id: &str, linkedin_urn: &str, at: i64) -> rusqlite::Result<bool> {
        self.record(
            id,
            at,
            "UPDATE proposals
             SET linkedin_urn = ?2, published_at = ?3, publishing_at = NULL, updated_at = ?3
             WHERE id = ?1 AND status = 'queued'",
            params![id, linkedin_urn, at],
        )
    }

    /// Clears the claims still held when the app starts: it quit while sending a part, so it may
    /// or may not be on LinkedIn. Sending it again could do it twice, so an approved proposal is
    /// marked failed, for the user to check and retry; one still in review only drops what the
    /// app planned on its own, which the user can still approve. Returns how many there were.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        let connection = self.db.connection();
        let failed = connection.execute(
            "UPDATE proposals
             SET status = 'failed', publishing_at = NULL, updated_at = ?1,
                 error = 'the app quit while publishing it: check LinkedIn before you retry, it may be there already'
             WHERE publishing_at IS NOT NULL AND status = 'queued'",
            [now()],
        )?;
        let dropped = connection.execute(
            "UPDATE proposals
             SET publishing_at = NULL, reaction_due_at = NULL, repost_due_at = NULL,
                 updated_at = ?1
             WHERE publishing_at IS NOT NULL AND status = 'proposed'",
            [now()],
        )?;
        Ok(failed + dropped)
    }

    /// When the app last acted on LinkedIn for the user: published a comment, reacted to a post
    /// or reposted one, so the next action, whichever kind, keeps its gap after it
    /// (src/pacing.rs); `None` before the first. E.g. a comment published at 11:00 and a like at
    /// 11:15 → 11:15.
    pub fn last_acted(&self) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            "SELECT max(at) FROM (
                 SELECT published_at AS at FROM proposals
                 UNION ALL SELECT reacted_at FROM proposals
                 UNION ALL SELECT reposted_at FROM proposals
             )",
            [],
            |row| row.get(0),
        )
    }

    /// When the latest part in the queue is due, a comment, reaction or repost, approved or
    /// planned on its own, to space the next one after it; `None` when the queue is empty. E.g.
    /// a comment due at 10:31 and a repost planned for 10:48 → 10:48.
    pub fn last_scheduled(&self) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            "SELECT max(at) FROM (
                 SELECT scheduled_at AS at FROM proposals
                 WHERE status = 'queued' AND published_at IS NULL
                 UNION ALL SELECT reaction_due_at FROM proposals
                 WHERE status IN ('proposed', 'queued')
                 UNION ALL SELECT repost_due_at FROM proposals
                 WHERE status IN ('proposed', 'queued')
             )",
            [],
            |row| row.get(0),
        )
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
        let sql = match part {
            Part::Reaction => {
                "UPDATE proposals SET reaction_due_at = ?2, updated_at = ?3
                 WHERE id = ?1 AND kind = 'comment' AND status = 'proposed'
                     AND planned_reaction IS NOT NULL"
            }
            Part::Repost => {
                "UPDATE proposals SET repost_due_at = ?2, updated_at = ?3
                 WHERE id = ?1 AND kind = 'comment' AND status = 'proposed'
                     AND planned_repost = 1 AND reposted_at IS NULL"
            }
            Part::Comment => return Ok(false),
        };
        let changed = self.db.connection().execute(sql, params![id, at, now()])?;
        Ok(changed == 1)
    }

    /// Drops one part's due time and releases the claim, after the app could not make it on its
    /// own; the proposal still waits for the user, who can approve it again. False when that part
    /// was not due (and always for a comment, which is never planned).
    pub fn unplan(&self, id: &str, part: Part) -> rusqlite::Result<bool> {
        let sql = match part {
            Part::Reaction => {
                "UPDATE proposals
                 SET reaction_due_at = NULL, publishing_at = NULL, updated_at = ?2
                 WHERE id = ?1 AND reaction_due_at IS NOT NULL"
            }
            Part::Repost => {
                "UPDATE proposals
                 SET repost_due_at = NULL, publishing_at = NULL, updated_at = ?2
                 WHERE id = ?1 AND repost_due_at IS NOT NULL"
            }
            Part::Comment => return Ok(false),
        };
        let changed = self.db.connection().execute(sql, params![id, now()])?;
        Ok(changed == 1)
    }

    /// Drops every reaction or repost the app planned on its own for posts still in review, when
    /// the user turns that kind off in Settings; what they approved stays scheduled. Returns how
    /// many were dropped.
    pub fn unplan_all(&self, part: Part) -> rusqlite::Result<usize> {
        let sql = match part {
            Part::Reaction => {
                "UPDATE proposals SET reaction_due_at = NULL, updated_at = ?1
                 WHERE status = 'proposed' AND reaction_due_at IS NOT NULL"
            }
            Part::Repost => {
                "UPDATE proposals SET repost_due_at = NULL, updated_at = ?1
                 WHERE status = 'proposed' AND repost_due_at IS NOT NULL"
            }
            Part::Comment => return Ok(0),
        };
        self.db.connection().execute(sql, [now()])
    }

    /// Runs `sql`, which records a part made at `at`, then settles the proposal, in one
    /// transaction. True when `sql` changed its row.
    fn record(
        &self,
        id: &str,
        at: i64,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(sql, params)?;
        settle(&transaction, id, at)?;
        transaction.commit()?;
        Ok(changed == 1)
    }
}

/// Publishes a proposal whose every part is done, at `at`: nothing is due or being sent, the
/// reaction it will give is given, the repost it will make is made, and its comment, if any, is
/// out. In review, that means it has no comment to approve and the app did everything else on
/// its own. Nothing changes for one with something left, or that is neither in review nor
/// approved.
///
/// | status     | reaction           | repost         | comment              | after       |
/// | ---------- | ------------------ | -------------- | -------------------- | ----------- |
/// | `queued`   | given              | made, or none  | published, or none   | `published` |
/// | `queued`   | given              | due            | published            | `queued`    |
/// | `proposed` | given on its own   | none           | none (no choices)    | `published` |
/// | `proposed` | given on its own   | none           | three choices        | `proposed`  |
/// | `proposed` | like given, celebrate planned | none | none               | `proposed`  |
/// | `declined` | any                | any            | any                  | `declined`  |
pub(super) fn settle(connection: &Connection, id: &str, at: i64) -> rusqlite::Result<()> {
    connection.execute(
        "UPDATE proposals SET status = 'published', updated_at = ?2
         WHERE id = ?1 AND status IN ('proposed', 'queued') AND publishing_at IS NULL
             AND reaction_due_at IS NULL AND repost_due_at IS NULL
             AND (planned_reaction IS NULL OR reaction IS planned_reaction)
             AND (planned_repost = 0 OR reposted_at IS NOT NULL)
             AND CASE status
                 WHEN 'queued' THEN text IS NULL OR published_at IS NOT NULL
                 ELSE NOT EXISTS (SELECT 1 FROM choices WHERE proposal_id = proposals.id)
             END",
        params![id, at],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::proposals::fixtures::{comment_at, get, in_review};
    use crate::models::proposals::{Action, Approval, Part, Reaction, Status};

    #[test]
    fn makes_a_reaction_on_its_own_and_publishes_a_post_with_nothing_else_left() {
        let db = Database::open_in_memory().unwrap();
        let like = in_review(&db, Reaction::Like, Action::None);

        assert!(db.proposals().plan(&like, Part::Reaction, 5_000).unwrap());
        // Paced with the queue, and due only once its time comes.
        assert_eq!(db.proposals().last_scheduled().unwrap(), Some(5_000));
        assert_eq!(db.proposals().next_due(4_999).unwrap(), None);
        let (due, part) = db.proposals().next_due(5_000).unwrap().unwrap();
        assert_eq!((due.id.as_str(), part), (like.as_str(), Part::Reaction));

        db.proposals().claim(&like, 5_000).unwrap();
        assert!(db.proposals().react(&like, Reaction::Like, 5_100).unwrap());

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

        db.proposals()
            .react(&id, Reaction::Insightful, 5_000)
            .unwrap();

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

    #[test]
    fn drops_a_part_the_app_could_not_make_on_its_own() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();
        db.proposals().claim(&id, 5_000).unwrap();

        assert!(db.proposals().unplan(&id, Part::Reaction).unwrap());
        assert!(!db.proposals().unplan(&id, Part::Reaction).unwrap());

        let dropped = get(&db, &id);
        assert_eq!(dropped.status, Status::Proposed);
        assert_eq!(dropped.reaction_due_at, None);
        // Released: it can be claimed again, e.g. once approved.
        assert!(db.proposals().claim(&id, 6_000).unwrap());
    }

    #[test]
    fn knows_when_the_queue_ends() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.proposals().last_scheduled().unwrap(), None);
        let id = in_review(&db, Reaction::Like, Action::Comment);

        db.proposals()
            .approve(&id, &comment_at("a", 7_000))
            .unwrap();
        assert_eq!(db.proposals().last_scheduled().unwrap(), Some(7_000));

        // A repost planned on its own after it counts too.
        let repost = in_review(&db, Reaction::Like, Action::Repost);
        db.proposals().plan(&repost, Part::Repost, 8_000).unwrap();
        assert_eq!(db.proposals().last_scheduled().unwrap(), Some(8_000));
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
        assert!(!db.proposals().sending().unwrap());
        assert!(db.proposals().claim(&id, 7_000).unwrap());
        assert!(db.proposals().sending().unwrap());
        assert!(!db.proposals().claim(&id, 7_100).unwrap());
        assert_eq!(due(9_000), None);

        db.proposals().react(&id, Reaction::Like, 7_100).unwrap();
        assert_eq!(get(&db, &id).status, Status::Queued);
        assert_eq!(due(9_000), Some((id.clone(), Part::Repost)));

        db.proposals().claim(&id, 8_000).unwrap();
        db.proposals().repost(&id, "urn:li:share:9", 8_000).unwrap();
        assert_eq!(due(9_000), Some((id.clone(), Part::Comment)));

        let urn = "urn:li:comment:(urn:li:activity:1,2)";
        db.proposals().claim(&id, 9_000).unwrap();
        assert!(db.proposals().publish(&id, urn, 9_100).unwrap());

        let published = get(&db, &id);
        assert_eq!(published.status, Status::Published);
        assert!(published.pending().is_empty());
        assert!(!db.proposals().sending().unwrap());
        assert_eq!(published.linkedin_urn.as_deref(), Some(urn));
        assert_eq!(due(20_000), None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(9_100));
        assert!(!db.proposals().publish(&id, urn, 10_000).unwrap());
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
        db.proposals().claim(&id, 7_000).unwrap();
        // A reaction the app was making on its own for a post still in review.
        let like = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&like, Part::Reaction, 7_000).unwrap();
        db.proposals().claim(&like, 7_000).unwrap();

        assert_eq!(db.proposals().fail_interrupted().unwrap(), 2);

        let failed = get(&db, &id);
        assert_eq!(failed.status, Status::Failed);
        assert!(failed.error.unwrap().contains("check LinkedIn"));
        // Retried by the user, it is queued again and can be claimed afresh.
        assert!(db.proposals().retry(&id).unwrap());
        assert!(db.proposals().claim(&id, 9_000).unwrap());
        // The one in review stays there, its plan dropped, for the user to approve.
        let dropped = get(&db, &like);
        assert_eq!(dropped.status, Status::Proposed);
        assert_eq!(dropped.reaction_due_at, None);
    }
}
