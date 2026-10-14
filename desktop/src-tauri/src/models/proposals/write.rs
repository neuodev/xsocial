//! What the writer does (src/engagement.rs, src/writer.rs): opening a proposal for each new post
//! and comment, storing what Claude suggests and writes, and recording a failure. Retrying a
//! failed proposal, which the user asks for, sends it back to the writer or to the queue.

use rusqlite::{Transaction, params};

use super::{Kind, Proposals, Suggestion, Written};
use crate::db::{new_id, now};
use crate::models::schedules;

impl Proposals<'_> {
    /// Starts a proposal for an activity, waiting to be written. `None` when the activity
    /// already has one: each activity is proposed for once, however many runs find it. The app
    /// opens them a scrape at a time ([`Self::open_for_scrape`]); only the tests open one alone.
    #[cfg(test)]
    pub fn open(&self, activity_id: &str, kind: Kind) -> rusqlite::Result<Option<super::Proposal>> {
        let id = new_id();
        let opened = self.db.connection().execute(
            "INSERT INTO proposals (id, activity_id, kind, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (activity_id) DO NOTHING",
            params![id, activity_id, kind, now()],
        )?;
        // Read back as every proposal is, with what was done on its activity (read.rs).
        if opened == 0 {
            return Ok(None);
        }
        self.get(&id)
    }

    /// Starts a proposal for each post and comment a scrape stored, and returns how many it
    /// started: a post gets a `comment` proposal, a comment a `reply`. An activity belongs to the
    /// scrape that first found it, so these are exactly the new ones: a post found again by a
    /// later run is not proposed for twice. Reactions are left out: there is nothing of the
    /// lead's own to answer.
    ///
    /// For example, a scrape that stored 2 posts, 1 comment and 4 reactions, and found 3 more
    /// posts it already had, starts 3.
    pub fn open_for_scrape(&self, scrape_id: &str) -> rusqlite::Result<usize> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let new: Vec<(String, Kind)> = {
            let mut statement = transaction.prepare(
                "SELECT id, CASE kind WHEN 'post' THEN 'comment' ELSE 'reply' END AS answer
                 FROM activities
                 WHERE scrape_id = ?1 AND kind IN ('post', 'comment')
                 ORDER BY created_at, rowid",
            )?;
            let rows = statement.query_map([scrape_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let time = now();
        let opened = {
            let mut insert = transaction.prepare(
                "INSERT INTO proposals (id, activity_id, kind, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT (activity_id) DO NOTHING",
            )?;
            new.iter()
                .map(|(activity_id, kind)| {
                    insert.execute(params![new_id(), activity_id, kind, time])
                })
                .sum::<rusqlite::Result<usize>>()?
        };
        transaction.commit()?;
        Ok(opened)
    }

    /// Records what Claude suggests doing with a post, and why, and makes it what the proposal
    /// will do: its reaction, and a repost when it suggests one. Stored as it is written, before
    /// its choices are proposed, as the post's summary is.
    ///
    /// | suggestion          | planned reaction | planned repost |
    /// | ------------------- | ---------------- | -------------- |
    /// | celebrate, `none`   | celebrate        | no             |
    /// | like, `repost`      | like             | yes            |
    /// | like, `comment`     | like             | no             |
    pub fn suggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET suggested_reaction = ?2, suggested_action = ?3, suggestion_reason = ?4,
                 planned_reaction = ?2, planned_repost = ?3 = 'repost', updated_at = ?5
             WHERE id = ?1",
            params![
                id,
                suggestion.reaction,
                suggestion.action,
                suggestion.reason,
                now()
            ],
        )?;
        Ok(changed == 1)
    }

    /// Stores Claude's choices for a proposal being written, replacing any it had, and puts it
    /// before the user. No choices for a post Claude suggests no comment on. False when the
    /// proposal is not being written (the user declined it meanwhile). One transaction, so the
    /// user never sees half of them.
    pub fn propose(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET status = 'proposed', error = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'writing'",
            params![id, now()],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        replace_choices(&transaction, id, choices)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Replaces the choices of a proposal waiting for the user with ones Claude rewrote while
    /// revising it with them; for a post without comments, it gives it some again. False when it
    /// is not waiting for the user (approved or declined meanwhile). One transaction, so the
    /// user never sees half of them.
    pub fn revise(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1 AND status = 'proposed'",
            params![id, now()],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        replace_choices(&transaction, id, choices)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Records why a proposal could not be written, or why an approved part of it could not be
    /// made (its schedule failed with it, models::schedules). False when it is neither being
    /// written nor queued: a part the app makes on its own for a post in review only fails its
    /// schedule, and the post stays in review.
    pub fn fail(&self, id: &str, error: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET status = 'failed', error = ?2, updated_at = ?3
             WHERE id = ?1 AND status IN ('writing', 'queued')",
            params![id, error, now()],
        )?;
        Ok(changed == 1)
    }

    /// Tries a failed proposal again, from the step that failed: writing, when nothing of it was
    /// approved; the queue, when it was, where each part whose schedule failed is scheduled
    /// again at its time (models::schedules, `reschedule_failed`), so it goes out next. A part
    /// made before the failure is not scheduled any more, so it is not made twice. False when
    /// it has not failed.
    ///
    /// | failed while                          | scheduled after       | back to   |
    /// | ------------------------------------- | --------------------- | --------- |
    /// | being written                         | nothing               | `writing` |
    /// | publishing its comment                | the comment, again    | `queued`  |
    /// | reacting, for a post with no comment  | the reaction, again   | `queued`  |
    pub fn retry(&self, id: &str) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let failed: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM proposals WHERE id = ?1 AND status = 'failed')",
            [id],
            |row| row.get(0),
        )?;
        if !failed {
            return Ok(false);
        }
        schedules::reschedule_failed(&transaction, id)?;
        transaction.execute(
            "UPDATE proposals
             SET status = CASE
                     WHEN EXISTS (
                         SELECT 1 FROM schedules
                         WHERE proposal_id = ?1 AND status IN ('scheduled', 'sending'))
                         THEN 'queued'
                     ELSE 'writing'
                 END,
                 error = NULL, updated_at = ?2
             WHERE id = ?1",
            params![id, now()],
        )?;
        transaction.commit()?;
        Ok(true)
    }
}

/// Replaces a proposal's choices with these, numbered 1, 2, 3 in their order, inside the
/// caller's transaction. Two picks among them break the table's unique index, which fails the
/// whole transaction.
fn replace_choices(
    transaction: &Transaction,
    proposal_id: &str,
    choices: &[Written],
) -> rusqlite::Result<()> {
    transaction.execute("DELETE FROM choices WHERE proposal_id = ?1", [proposal_id])?;
    let mut insert = transaction.prepare(
        "INSERT INTO choices (id, proposal_id, position, text, reason, pick)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    (1..).zip(choices).try_for_each(|(position, choice)| {
        insert
            .execute(params![
                new_id(),
                proposal_id,
                position,
                choice.text,
                choice.reason,
                choice.pick
            ])
            .map(drop)
    })
}

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::activities::{Found, Kind as ActivityKind, Target};
    use crate::models::proposals::fixtures::{
        being_written, comment_at, get, in_review, suggestion, with_post, written,
    };
    use crate::models::proposals::{Action, Approval, Kind, Part, Reaction, Status};
    use crate::models::scrapes::Source;

    #[test]
    fn opens_one_proposal_per_activity() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);

        let first = db.proposals().open(&activity, Kind::Comment).unwrap();
        let again = db.proposals().open(&activity, Kind::Comment).unwrap();

        let first = first.unwrap();
        assert_eq!(first.status, Status::Writing);
        assert!(first.choices.is_empty());
        assert_eq!(again, None);
        assert_eq!(db.proposals().in_status(Status::Writing).unwrap().len(), 1);
    }

    #[test]
    fn opens_proposals_for_the_new_posts_and_comments_of_a_scrape() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let run = db.runs().start(None).unwrap();
        let scrape = db
            .scrapes()
            .start(&run.id, &lead.id, Source::Posts)
            .unwrap();
        let found = |kind, id: &str| Found {
            kind,
            external_id: id.to_string(),
            url: format!("https://www.linkedin.com/feed/{id}"),
            text: None,
            occurred_at: None,
            target: (kind != ActivityKind::Post).then(|| Target {
                url: "https://www.linkedin.com/posts/x".to_string(),
                text: None,
                author: None,
                author_picture: None,
                author_url: None,
            }),
            engagement: None,
            raw: "{}".to_string(),
        };
        db.activities()
            .record(
                &lead.id,
                &scrape.id,
                &[
                    found(ActivityKind::Post, "p"),
                    found(ActivityKind::Comment, "c"),
                    found(ActivityKind::Reaction, "r"),
                ],
            )
            .unwrap();

        assert_eq!(db.proposals().open_for_scrape(&scrape.id).unwrap(), 2);
        assert_eq!(db.proposals().open_for_scrape(&scrape.id).unwrap(), 0);
        let kinds: Vec<Kind> = db
            .proposals()
            .in_status(Status::Writing)
            .unwrap()
            .into_iter()
            .map(|proposal| proposal.kind)
            .collect();
        assert_eq!(kinds, [Kind::Comment, Kind::Reply]);
    }

    #[test]
    fn stores_what_claude_suggests_and_makes_it_what_the_post_will_get() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        assert_eq!(get(&db, &id).suggestion, None);

        // Each one goes in and comes back as it was; only a repost is planned to be reposted.
        for (suggested, repost) in [
            (suggestion(Reaction::Celebrate, Action::None), false),
            (suggestion(Reaction::Like, Action::Repost), true),
            (suggestion(Reaction::Insightful, Action::Comment), false),
        ] {
            assert!(db.proposals().suggest(&id, &suggested).unwrap());
            let stored = get(&db, &id);
            assert_eq!(stored.planned_reaction, Some(suggested.reaction));
            assert_eq!(stored.planned_repost, repost);
            assert_eq!(stored.suggestion, Some(suggested));
        }
    }

    #[test]
    fn stores_the_choices_in_order_and_puts_them_before_the_user() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        let stored = db
            .proposals()
            .propose(
                &id,
                &[written("a", false), written("b", true), written("c", false)],
            )
            .unwrap();

        assert!(stored);
        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Proposed);
        let summary: Vec<(i64, &str, bool)> = proposal
            .choices
            .iter()
            .map(|c| (c.position, c.text.as_str(), c.pick))
            .collect();
        assert_eq!(summary, [(1, "a", false), (2, "b", true), (3, "c", false)]);
        assert_eq!(proposal.choices[1].reason, "because b");
    }

    #[test]
    fn puts_a_post_before_the_user_without_comments() {
        let db = Database::open_in_memory().unwrap();

        let id = in_review(&db, Reaction::Like, Action::None);

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Proposed);
        assert!(proposal.choices.is_empty());
    }

    #[test]
    fn refuses_two_picks() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        let result = db
            .proposals()
            .propose(&id, &[written("a", true), written("b", true)]);

        assert!(result.is_err());
        // The transaction rolled back: still being written, with no choices.
        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Writing);
        assert!(proposal.choices.is_empty());
    }

    #[test]
    fn does_not_propose_what_the_user_already_declined() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        db.proposals()
            .fail(&id, "Claude Code is not installed")
            .unwrap();
        assert!(db.proposals().decline(&id).unwrap());

        let stored = db.proposals().propose(&id, &[written("a", true)]);

        assert!(!stored.unwrap());
        assert_eq!(get(&db, &id).status, Status::Declined);
    }

    #[test]
    fn revises_only_what_waits_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        assert!(!db.proposals().revise(&id, &[written("x", true)]).unwrap());
        db.proposals()
            .propose(&id, &[written("a", true), written("b", false)])
            .unwrap();

        assert!(
            db.proposals()
                .revise(&id, &[written("c", false), written("d", true)])
                .unwrap()
        );

        let revised = get(&db, &id);
        let texts: Vec<(&str, bool)> = revised
            .choices
            .iter()
            .map(|choice| (choice.text.as_str(), choice.pick))
            .collect();
        assert_eq!(texts, [("c", false), ("d", true)]);
        assert_eq!(revised.status, Status::Proposed);
        db.proposals().decline(&id).unwrap();
        assert!(!db.proposals().revise(&id, &[written("e", true)]).unwrap());
    }

    #[test]
    fn gives_a_post_without_comments_some_again_when_revised() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);

        assert!(db.proposals().revise(&id, &[written("a", true)]).unwrap());

        assert_eq!(get(&db, &id).choices.len(), 1);
    }

    #[test]
    fn records_why_writing_failed() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        assert!(db.proposals().fail(&id, "timed out").unwrap());
        assert!(!db.proposals().fail(&id, "again").unwrap());

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Failed);
        assert_eq!(proposal.error.as_deref(), Some("timed out"));
    }

    #[test]
    fn retries_from_the_step_that_failed() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        assert!(!db.proposals().retry(&id).unwrap());
        db.proposals().fail(&id, "timed out").unwrap();
        assert!(db.proposals().retry(&id).unwrap());
        let retried = get(&db, &id);
        assert_eq!((retried.status, retried.error), (Status::Writing, None));

        // Its comment failed to publish: back to the queue.
        db.proposals().propose(&id, &[written("a", true)]).unwrap();
        db.proposals().approve(&id, &comment_at("a", 5)).unwrap();
        db.proposals().fail(&id, "Publora is down").unwrap();
        assert!(db.proposals().retry(&id).unwrap());
        assert_eq!(get(&db, &id).status, Status::Queued);

        // A post approved for its reaction alone, which failed: back to the queue too.
        let like = in_review(&db, Reaction::Like, Action::None);
        let reaction = Approval {
            comment: None,
            reaction_at: Some(5),
            repost_at: None,
        };
        db.proposals().approve(&like, &reaction).unwrap();
        db.proposals().fail(&like, "Publora is down").unwrap();
        assert!(db.proposals().retry(&like).unwrap());
        assert_eq!(get(&db, &like).pending(), [Part::Reaction]);
    }
}
