//! What the user does with a proposal (in the window, or through Claude in a chat): change what a
//! post in review will do, approve it, decline it, or take it back out of the queue.
//!
//! Only a post in review (`kind` 'comment', `status` 'proposed') can be changed: once approved,
//! it is cancelled back to review first ([`Proposals::unqueue`]). Each change that could leave
//! nothing for it to do settles it ([`settle`]): e.g. removing the comment of a post whose like
//! the app already gave on its own publishes it.

use rusqlite::{OptionalExtension, params};

use super::queue::settle;
use super::{Action, Approval, Part, Proposals, Reaction, Suggestion};
use crate::db::now;
use crate::models::engagements::Content;
use crate::models::schedules;

impl Proposals<'_> {
    /// Replaces what Claude suggests doing with a post, as the user asked it to in a chat (e.g.
    /// "no comments on reposts"), and what the proposal will do with it, as `suggest` does
    /// (write.rs). A suggestion other than commenting removes the comments, so approving it sends
    /// none; a repost no longer suggested is no longer planned either. False when the proposal is
    /// not a post in review, so it is changed nowhere else.
    ///
    /// | kind      | status before | action             | result                           |
    /// | --------- | ------------- | ------------------ | -------------------------------- |
    /// | `comment` | `proposed`    | `comment`          | true, replaced, choices kept     |
    /// | `comment` | `proposed`    | `none` or `repost` | true, replaced, choices removed  |
    /// | `comment` | anything else | any                | false, unchanged                 |
    /// | `reply`   | any           | any                | false, unchanged                 |
    pub fn resuggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let time = now();
        let changed = transaction.execute(
            "UPDATE proposals
             SET suggested_reaction = ?2, suggested_action = ?3, suggestion_reason = ?4,
                 planned_reaction = ?2, planned_repost = ?3 = 'repost', updated_at = ?5
             WHERE id = ?1 AND status = 'proposed' AND kind = 'comment'",
            params![
                id,
                suggestion.reaction,
                suggestion.action,
                suggestion.reason,
                time
            ],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if suggestion.action != Action::Comment {
            transaction.execute("DELETE FROM choices WHERE proposal_id = ?1", [id])?;
        }
        if suggestion.action != Action::Repost {
            schedules::cancel_waiting(&transaction, id, Some(Part::Repost))?;
        }
        // A reaction planned on its own gives the new one.
        schedules::retarget_reaction(&transaction, id, suggestion.reaction)?;
        settle(&transaction, id, time)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Changes the reaction a post in review will get, leaving Claude's suggestion as it was. It
    /// is settled when the app had already given that very reaction on its own and nothing else
    /// is left. False when it is not a post in review.
    pub fn plan_reaction(&self, id: &str, reaction: Reaction) -> rusqlite::Result<bool> {
        self.in_review(id, |transaction, time| {
            schedules::retarget_reaction(transaction, id, reaction)?;
            transaction.execute(
                "UPDATE proposals SET planned_reaction = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, reaction, time],
            )
        })
    }

    /// Sets whether a post in review will be reposted. One no longer to be reposted drops a
    /// repost planned on its own, and is settled when nothing else is left. False when it is
    /// not a post in review.
    ///
    /// | repost | repost due on its own | after                      |
    /// | ------ | --------------------- | -------------------------- |
    /// | true   | none                  | will repost once approved  |
    /// | false  | at 10:20              | won't repost, nothing due  |
    pub fn plan_repost(&self, id: &str, repost: bool) -> rusqlite::Result<bool> {
        self.in_review(id, |transaction, time| {
            if !repost {
                schedules::cancel_waiting(transaction, id, Some(Part::Repost))?;
            }
            transaction.execute(
                "UPDATE proposals SET planned_repost = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, repost, time],
            )
        })
    }

    /// Removes the comments of a post in review, so approving it sends only its reaction and
    /// repost; settled when the app already made those on its own. False when it is not a post
    /// in review: a reply is only its comment, so it is declined instead.
    pub fn remove_choices(&self, id: &str) -> rusqlite::Result<bool> {
        self.in_review(id, |transaction, _| {
            transaction.execute("DELETE FROM choices WHERE proposal_id = ?1", [id])
        })
    }

    /// Approves a proposal in review, scheduling what `approval` holds (models::schedules): its
    /// reaction (the one it will give), its repost, and its comment (a choice as the user left
    /// it), each at its time. A part already scheduled, planned on its own (Settings), keeps its
    /// time. False, scheduling nothing, when it is not waiting for the user.
    ///
    /// | approval                         | reaction due before | schedules after               |
    /// | -------------------------------- | ------------------- | ----------------------------- |
    /// | like at 10:14, comment at 10:31  | none                | like 10:14, comment 10:31     |
    /// | like at 10:14, comment at 10:31  | 10:05 (on its own)  | like 10:05, comment 10:31     |
    pub fn approve(&self, id: &str, approval: &Approval) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let reaction: Option<Option<Reaction>> = transaction
            .query_row(
                "UPDATE proposals SET status = 'queued', updated_at = ?2
                 WHERE id = ?1 AND status = 'proposed'
                 RETURNING planned_reaction",
                params![id, now()],
                |row| row.get(0),
            )
            .optional()?;
        // Dropping the transaction without committing rolls it back.
        let Some(reaction) = reaction else {
            return Ok(false);
        };
        let reaction = reaction.map(|reaction| Content::Reaction { reaction });
        let repost = Some(Content::Repost);
        let comment = approval
            .comment
            .as_ref()
            .map(|(text, at)| (Content::Comment { text: text.clone() }, *at));
        let parts = [
            reaction.zip(approval.reaction_at),
            repost.zip(approval.repost_at),
            comment,
        ];
        for (content, at) in parts.into_iter().flatten() {
            schedules::schedule(&transaction, id, &content, at)?;
        }
        transaction.commit()?;
        Ok(true)
    }

    /// Turns a proposal down: one in review, or one that failed and is not worth retrying (its
    /// error is cleared, as it no longer applies). What is still scheduled for it, approved or
    /// planned on its own, is cancelled. False otherwise, and while a part of it is being sent.
    pub fn decline(&self, id: &str) -> rusqlite::Result<bool> {
        self.unschedule(
            id,
            "UPDATE proposals SET status = 'declined', error = NULL, updated_at = ?2
             WHERE id = ?1 AND status IN ('proposed', 'failed')",
        )
    }

    /// Takes a queued proposal out of the queue, back to the user's review with its choices, as
    /// if it had never been approved: what is still scheduled for it is cancelled; what was
    /// made already stays made. False when it is not queued, a sender has claimed one of its
    /// parts (it is on its way to LinkedIn), or its comment is out already.
    pub fn unqueue(&self, id: &str) -> rusqlite::Result<bool> {
        self.unschedule(
            id,
            "UPDATE proposals SET status = 'proposed', updated_at = ?2
             WHERE id = ?1 AND status = 'queued'
                 AND id IN (SELECT id FROM proposals_engaged_view WHERE published_at IS NULL)",
        )
    }

    // Runs `sql` on the proposal (?1 its id, ?2 the time) unless a part of it is being sent, and
    // cancels what is still scheduled for it, in one transaction. False, changing nothing, when
    // a part is being sent or `sql` matched no row.
    fn unschedule(&self, id: &str, sql: &str) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let sending: bool = transaction.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM schedules WHERE proposal_id = ?1 AND status = 'sending')",
            [id],
            |row| row.get(0),
        )?;
        if sending || transaction.execute(sql, params![id, now()])? == 0 {
            return Ok(false);
        }
        schedules::cancel_waiting(&transaction, id, None)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Runs `change` on a post in review, at one time, then settles it, all in one transaction.
    /// False, changing nothing, when `id` is not a post in review.
    fn in_review(
        &self,
        id: &str,
        change: impl FnOnce(&rusqlite::Transaction, i64) -> rusqlite::Result<usize>,
    ) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let reviewed: bool = transaction.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM proposals WHERE id = ?1 AND status = 'proposed' AND kind = 'comment'
             )",
            [id],
            |row| row.get(0),
        )?;
        if !reviewed {
            return Ok(false);
        }
        let time = now();
        change(&transaction, time)?;
        transaction.execute(
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1",
            params![id, time],
        )?;
        settle(&transaction, id, time)?;
        transaction.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::proposals::fixtures::{
        being_written, comment_at, get, in_review, suggestion, with_post, written,
    };
    use crate::models::proposals::{Action, Approval, Kind, Part, Reaction, Status};

    #[test]
    fn resuggests_only_a_post_in_review_dropping_comments_it_no_longer_suggests() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        let comment = suggestion(Reaction::Like, Action::Comment);

        // Still being written: not the user's to review yet.
        assert!(!db.proposals().resuggest(&id, &comment).unwrap());
        db.proposals().propose(&id, &[written("a", true)]).unwrap();

        assert!(db.proposals().resuggest(&id, &comment).unwrap());
        assert_eq!(get(&db, &id).choices.len(), 1);

        let repost = suggestion(Reaction::Insightful, Action::Repost);
        assert!(db.proposals().resuggest(&id, &repost).unwrap());
        let resuggested = get(&db, &id);
        assert!(resuggested.choices.is_empty());
        assert_eq!(resuggested.planned_reaction, Some(Reaction::Insightful));
        assert!(resuggested.planned_repost);
        assert_eq!(resuggested.suggestion, Some(repost.clone()));

        // Settled by the user: left as it was.
        db.proposals().decline(&id).unwrap();
        assert!(!db.proposals().resuggest(&id, &repost).unwrap());
    }

    #[test]
    fn changes_what_a_post_in_review_will_do() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);

        assert!(db.proposals().plan_reaction(&id, Reaction::Love).unwrap());
        assert!(db.proposals().plan_repost(&id, true).unwrap());
        db.proposals().plan(&id, Part::Repost, 5_000).unwrap();
        assert!(db.proposals().remove_choices(&id).unwrap());

        let changed = get(&db, &id);
        assert_eq!(changed.planned_reaction, Some(Reaction::Love));
        assert!(changed.planned_repost);
        assert!(changed.choices.is_empty());
        // Claude's suggestion stays as it was, to compare with what the user sent.
        assert_eq!(
            changed.suggestion,
            Some(suggestion(Reaction::Like, Action::Comment))
        );

        // No longer to be reposted: the repost planned on its own goes too.
        assert!(db.proposals().plan_repost(&id, false).unwrap());
        assert_eq!(get(&db, &id).repost_due_at, None);

        // Once approved, it is no longer the user's to change.
        let reaction = Approval {
            comment: None,
            reaction_at: Some(6_000),
            repost_at: None,
        };
        db.proposals().approve(&id, &reaction).unwrap();
        assert!(!db.proposals().plan_reaction(&id, Reaction::Like).unwrap());
        assert!(!db.proposals().plan_repost(&id, true).unwrap());
        assert!(!db.proposals().remove_choices(&id).unwrap());
    }

    #[test]
    fn removing_the_comment_publishes_a_post_whose_reaction_was_made_on_its_own() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();
        db.proposals().react(&id, Reaction::Like, 5_000).unwrap();
        assert_eq!(get(&db, &id).status, Status::Proposed);

        db.proposals().remove_choices(&id).unwrap();

        assert_eq!(get(&db, &id).status, Status::Published);
    }

    #[test]
    fn choosing_another_reaction_than_the_one_given_on_its_own_keeps_the_post_in_review() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        // The app gave the like on its own; the user then chooses Celebrate and drops the comment.
        db.proposals().react(&id, Reaction::Like, 5_000).unwrap();

        db.proposals()
            .plan_reaction(&id, Reaction::Celebrate)
            .unwrap();
        db.proposals().remove_choices(&id).unwrap();

        // Celebrate is not given yet, so approving still has it to send.
        assert_eq!(get(&db, &id).status, Status::Proposed);
    }

    #[test]
    fn a_reply_has_no_reaction_or_repost_to_change() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let reply = db
            .proposals()
            .open(&activity, Kind::Reply)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&reply.id, &[written("a", true)])
            .unwrap();

        assert!(
            !db.proposals()
                .plan_reaction(&reply.id, Reaction::Like)
                .unwrap()
        );
        assert!(!db.proposals().plan_repost(&reply.id, true).unwrap());
        assert!(!db.proposals().remove_choices(&reply.id).unwrap());
        assert_eq!(get(&db, &reply.id).choices.len(), 1);
    }

    #[test]
    fn approves_the_comment() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        // Still being written: nothing to approve yet.
        let approval = comment_at("Congrats!", 5);
        assert!(!db.proposals().approve(&id, &approval).unwrap());
        db.proposals().propose(&id, &[written("a", true)]).unwrap();
        assert!(db.proposals().approve(&id, &approval).unwrap());

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Queued);
        assert_eq!(proposal.text.as_deref(), Some("Congrats!"));
        assert_eq!(proposal.scheduled_at, Some(5));
        assert_eq!(proposal.pending(), [Part::Comment]);
    }

    // Each part approved is a schedule holding what it sends: the reaction the user chose in
    // review, the repost, and the comment as they left it.
    #[test]
    fn schedules_what_each_approved_part_sends() {
        use crate::models::engagements::Content;

        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals()
            .plan_reaction(&id, Reaction::Celebrate)
            .unwrap();
        db.proposals().plan_repost(&id, true).unwrap();
        let approval = Approval {
            reaction_at: Some(10),
            repost_at: Some(20),
            ..comment_at("Congrats!", 30)
        };

        db.proposals().approve(&id, &approval).unwrap();

        let scheduled: Vec<(Content, i64)> = db
            .schedules()
            .for_proposal(&id)
            .unwrap()
            .into_iter()
            .map(|schedule| (schedule.content, schedule.due_at))
            .collect();
        assert_eq!(
            scheduled,
            [
                (
                    Content::Reaction {
                        reaction: Reaction::Celebrate
                    },
                    10
                ),
                (Content::Repost, 20),
                (
                    Content::Comment {
                        text: "Congrats!".to_string()
                    },
                    30
                ),
            ]
        );
    }

    #[test]
    fn approving_keeps_a_part_already_planned_on_its_own_at_its_time() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals().plan(&id, Part::Reaction, 4_000).unwrap();

        let approval = Approval {
            comment: Some(("a".to_string(), 9_000)),
            reaction_at: Some(6_000),
            repost_at: None,
        };
        db.proposals().approve(&id, &approval).unwrap();

        let approved = get(&db, &id);
        assert_eq!(approved.reaction_due_at, Some(4_000));
        assert_eq!(approved.pending(), [Part::Reaction, Part::Comment]);
    }

    #[test]
    fn declines_only_what_waits_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        assert!(!db.proposals().decline(&id).unwrap());
        db.proposals().propose(&id, &[written("a", true)]).unwrap();
        assert!(db.proposals().decline(&id).unwrap());
        assert!(!db.proposals().decline(&id).unwrap());
    }

    #[test]
    fn declining_drops_what_was_planned_on_its_own() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();

        assert!(db.proposals().decline(&id).unwrap());

        assert_eq!(get(&db, &id).reaction_due_at, None);
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);
    }

    #[test]
    fn unqueues_a_proposal_back_to_review_unless_it_is_on_its_way() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        // Not queued yet: nothing to take back.
        assert!(!db.proposals().unqueue(&id).unwrap());
        let approval = Approval {
            comment: Some(("a".to_string(), 7_000)),
            reaction_at: Some(6_000),
            repost_at: None,
        };

        db.proposals().approve(&id, &approval).unwrap();
        assert!(db.proposals().unqueue(&id).unwrap());

        let back = get(&db, &id);
        assert_eq!(back.status, Status::Proposed);
        assert_eq!((back.text, back.scheduled_at), (None, None));
        assert_eq!(back.reaction_due_at, None);
        assert_eq!(back.choices.len(), 1);
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);

        // Approved again and claimed by a sender, it can no longer be taken back.
        db.proposals().approve(&id, &approval).unwrap();
        db.schedules().claim(&id, Part::Comment).unwrap().unwrap();
        assert!(!db.proposals().unqueue(&id).unwrap());
    }
}
