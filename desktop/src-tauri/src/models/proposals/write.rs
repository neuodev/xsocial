//! What the writer does (src/engagement.rs, src/writer.rs): opening a proposal for each new post
//! and comment, storing what Claude suggests and writes, and recording a failure. Retrying a
//! failed proposal, which the user asks for, sends it back to the writer.

use rusqlite::{Transaction, params};

use super::{Action, Kind, Proposals, Suggestion, Written};
use crate::db::{new_id, now};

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

    /// Records what Claude suggests doing with a post, and why: stored as it is written, before
    /// its choices are proposed, as the post's summary is. Also how Claude replaces it when the
    /// user asks it to in a chat. False for an unknown id.
    pub fn suggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET suggested_reaction = ?2, suggested_action = ?3, suggestion_reason = ?4,
                 updated_at = ?5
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

    /// Replaces what Claude suggests doing with a written post, as the user asked it to in a chat
    /// (e.g. "no comments on reposts"). A suggestion other than commenting removes the comments,
    /// which it no longer suggests. False when the proposal is not a written post.
    ///
    /// | kind      | status    | action             | result                          |
    /// | --------- | --------- | ------------------ | ------------------------------- |
    /// | `comment` | `written` | `comment`          | true, replaced, choices kept    |
    /// | `comment` | `written` | `none` or `repost` | true, replaced, choices removed |
    /// | `comment` | other     | any                | false, unchanged                |
    /// | `reply`   | any       | any                | false, unchanged                |
    pub fn resuggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals
             SET suggested_reaction = ?2, suggested_action = ?3, suggestion_reason = ?4,
                 updated_at = ?5
             WHERE id = ?1 AND status = 'written' AND kind = 'comment'",
            params![
                id,
                suggestion.reaction,
                suggestion.action,
                suggestion.reason,
                now()
            ],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if suggestion.action != Action::Comment {
            transaction.execute("DELETE FROM choices WHERE proposal_id = ?1", [id])?;
        }
        transaction.commit()?;
        Ok(true)
    }

    /// Stores Claude's choices for a proposal being written, replacing any it had: it is
    /// written. No choices for a post Claude suggests no comment on. False when the proposal is
    /// not being written. One transaction, so the user never sees half of them.
    pub fn propose(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET status = 'written', error = NULL, updated_at = ?2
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

    /// Replaces the choices of a written proposal with ones Claude rewrote while revising it with
    /// the user; for a post without comments, it gives it some again. False when it is not
    /// written (still being written, or failed). One transaction, so the user never sees half of
    /// them.
    pub fn revise(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1 AND status = 'written'",
            params![id, now()],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        replace_choices(&transaction, id, choices)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Records why a proposal could not be written. False when it is not being written. A
    /// schedule that fails to go out fails on its own (models::schedules): the proposal is not
    /// what failed.
    pub fn fail(&self, id: &str, error: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET status = 'failed', error = ?2, updated_at = ?3
             WHERE id = ?1 AND status = 'writing'",
            params![id, error, now()],
        )?;
        Ok(changed == 1)
    }

    /// Tries writing a failed proposal again: back to `writing`, its error cleared, for the
    /// writer to take. False when it has not failed.
    pub fn retry(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET status = 'writing', error = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'failed'",
            params![id, now()],
        )?;
        Ok(changed == 1)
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
        being_written, get, suggestion, with_post, written, written_post,
    };
    use crate::models::proposals::{Action, Kind, Reaction, Status};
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
    fn stores_what_claude_suggests() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        assert_eq!(get(&db, &id).suggestion, None);

        // Each one goes in and comes back as it was.
        for suggested in [
            suggestion(Reaction::Celebrate, Action::None),
            suggestion(Reaction::Like, Action::Repost),
            suggestion(Reaction::Insightful, Action::Comment),
        ] {
            assert!(db.proposals().suggest(&id, &suggested).unwrap());
            assert_eq!(get(&db, &id).suggestion, Some(suggested));
        }
    }

    #[test]
    fn resuggests_only_a_written_post_dropping_comments_it_no_longer_suggests() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        let comment = suggestion(Reaction::Like, Action::Comment);

        // Still being written: not Claude's to change yet.
        assert!(!db.proposals().resuggest(&id, &comment).unwrap());
        db.proposals().propose(&id, &[written("a", true)]).unwrap();

        assert!(db.proposals().resuggest(&id, &comment).unwrap());
        assert_eq!(get(&db, &id).choices.len(), 1);

        let repost = suggestion(Reaction::Insightful, Action::Repost);
        assert!(db.proposals().resuggest(&id, &repost).unwrap());
        let resuggested = get(&db, &id);
        assert!(resuggested.choices.is_empty());
        assert_eq!(resuggested.suggestion, Some(repost));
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
        assert_eq!(proposal.status, Status::Written);
        let summary: Vec<(i64, &str, bool)> = proposal
            .choices
            .iter()
            .map(|c| (c.position, c.text.as_str(), c.pick))
            .collect();
        assert_eq!(summary, [(1, "a", false), (2, "b", true), (3, "c", false)]);
        assert_eq!(proposal.choices[1].reason, "because b");
    }

    #[test]
    fn writes_a_post_without_comments() {
        let db = Database::open_in_memory().unwrap();

        let id = written_post(&db, Reaction::Like, Action::None);

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Written);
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
    fn does_not_propose_what_failed_to_be_written() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);
        db.proposals()
            .fail(&id, "Claude Code is not installed")
            .unwrap();

        let stored = db.proposals().propose(&id, &[written("a", true)]);

        assert!(!stored.unwrap());
        assert_eq!(get(&db, &id).status, Status::Failed);
    }

    #[test]
    fn revises_only_what_is_written() {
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
        assert_eq!(revised.status, Status::Written);
    }

    #[test]
    fn gives_a_post_without_comments_some_again_when_revised() {
        let db = Database::open_in_memory().unwrap();
        let id = written_post(&db, Reaction::Like, Action::None);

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
    fn a_failure_settled_no_longer_waits_on_writing() {
        let db = Database::open_in_memory().unwrap();
        let settled = being_written(&db);
        let waiting = being_written(&db);
        for id in [&settled, &waiting] {
            db.proposals().fail(id, "timed out").unwrap();
        }
        // A proposal still being written stays, its activity settled or not.
        let writing = being_written(&db);
        for id in [&settled, &writing] {
            let activity_id = get(&db, id).activity_id;
            db.activities().settle(&activity_id, 5_000).unwrap();
        }

        let failed: Vec<String> = db
            .proposals()
            .in_status(Status::Failed)
            .unwrap()
            .into_iter()
            .map(|proposal| proposal.id)
            .collect();

        assert_eq!(failed, [waiting]);
        assert_eq!(db.proposals().count(Status::Failed).unwrap(), 1);
        assert_eq!(db.proposals().count(Status::Writing).unwrap(), 1);
        // Its status is kept: retrying it writes it again.
        assert_eq!(get(&db, &settled).status, Status::Failed);
    }

    #[test]
    fn retries_writing_what_failed() {
        let db = Database::open_in_memory().unwrap();
        let id = being_written(&db);

        assert!(!db.proposals().retry(&id).unwrap());
        db.proposals().fail(&id, "timed out").unwrap();
        assert!(db.proposals().retry(&id).unwrap());
        let retried = get(&db, &id);
        assert_eq!((retried.status, retried.error), (Status::Writing, None));

        // A written one cannot fail: what goes wrong after is its schedules'.
        db.proposals().propose(&id, &[written("a", true)]).unwrap();
        assert!(!db.proposals().fail(&id, "Publora is down").unwrap());
    }
}
