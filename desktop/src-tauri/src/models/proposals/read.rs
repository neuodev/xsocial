//! Reading proposals: one by its id or its activity, those in one status, and the counts and
//! history the rest of the app asks for. A proposal is read from the view `proposals_engaged_view`
//! (migrations/0037_engagements.sql): its row, with what was done on its activity (its reaction,
//! repost and comment, from the engagements) under the names those columns had.

use rusqlite::{OptionalExtension, params};

use super::{Choice, Proposal, Proposals, Status};

/// A post in review the app queues on its own. One rule: it has a reaction the app makes on its
/// own (React on its own, in Settings: planned in the queue, or already made), and no comment.
/// Nothing else counts. Still `proposed` in the table, so turning React on its own off drops the
/// planned reaction and brings the post back to review (`unplan_all`, queue.rs), and declining
/// it still cancels it; but it is listed and counted with the queued ones.
///
/// | reaction                 | comment choices | queued on its own |
/// | ------------------------ | --------------- | ----------------- |
/// | planned on its own       | none            | yes               |
/// | made on its own          | none            | yes               |
/// | planned on its own       | three           | no                |
/// | waits (auto react off)   | none            | no                |
/// | none (a reply)           | three           | no                |
const ON_ITS_OWN: &str = "(proposals.status = 'proposed'
     AND proposals.planned_reaction IS NOT NULL
     AND (proposals.reaction_due_at IS NOT NULL
          OR proposals.reaction IS proposals.planned_reaction)
     AND NOT EXISTS (SELECT 1 FROM choices WHERE choices.proposal_id = proposals.id))";

/// Which proposals the Proposals screen lists under a status: its own, but for the posts with a
/// reaction made on its own and no comment ([`ON_ITS_OWN`]), which move from "To review" to
/// "Queued".
fn listed_as(status: Status) -> String {
    match status {
        Status::Proposed => format!("proposals.status = 'proposed' AND NOT {ON_ITS_OWN}"),
        Status::Queued => format!("(proposals.status = 'queued' OR {ON_ITS_OWN})"),
        other => format!("proposals.status = '{}'", other.as_str()),
    }
}

impl Proposals<'_> {
    /// The proposal with this id, with its choices; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Proposal>> {
        let proposal = self
            .db
            .connection()
            .query_row(
                "SELECT * FROM proposals_engaged_view WHERE id = ?1",
                [id],
                Proposal::from_row,
            )
            .optional()?;
        proposal
            .map(|proposal| self.with_choices(proposal))
            .transpose()
    }

    /// The proposal answering an activity, with its choices; `None` when it has none (a
    /// reaction of the lead's, or an activity found before proposals existed).
    pub fn for_activity(&self, activity_id: &str) -> rusqlite::Result<Option<Proposal>> {
        let proposal = self
            .db
            .connection()
            .query_row(
                "SELECT * FROM proposals_engaged_view WHERE activity_id = ?1",
                [activity_id],
                Proposal::from_row,
            )
            .optional()?;
        proposal
            .map(|proposal| self.with_choices(proposal))
            .transpose()
    }

    /// The proposals in one status, with their choices: oldest first, so the writer takes them
    /// in the order they came, and the user reads them in that order too.
    pub fn in_status(&self, status: Status) -> rusqlite::Result<Vec<Proposal>> {
        let proposals = {
            let connection = self.db.connection();
            let mut statement = connection.prepare(&format!(
                "SELECT * FROM proposals_engaged_view AS proposals WHERE {} ORDER BY created_at, rowid",
                listed_as(status)
            ))?;
            let rows = statement.query_map([], Proposal::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        proposals
            .into_iter()
            .map(|proposal| self.with_choices(proposal))
            .collect()
    }

    /// How many proposals are listed under one status ([`listed_as`]), e.g. 4 waiting for the
    /// user's review: the counts on the Proposals screen's pills.
    pub fn count(&self, status: Status) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            &format!(
                "SELECT count(*) FROM proposals_engaged_view AS proposals WHERE {}",
                listed_as(status)
            ),
            [],
            |row| row.get(0),
        )
    }

    /// The comments the user approved for a lead before, newest first, at most `limit`: shown to
    /// Claude as examples of what the user likes. A post approved without a comment adds none.
    ///
    /// For example, after approving "Congrats!" then "Well said." for Jane, with `limit` 10:
    /// `["Well said.", "Congrats!"]`.
    pub fn approved_for_lead(&self, lead_id: &str, limit: u32) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT proposals.text FROM proposals
             JOIN activities ON activities.id = proposals.activity_id
             WHERE activities.lead_id = ?1 AND proposals.status IN ('queued', 'published')
                 AND proposals.text IS NOT NULL
             ORDER BY proposals.updated_at DESC, proposals.rowid DESC
             LIMIT ?2",
        )?;
        let rows = statement.query_map(params![lead_id, limit], |row| row.get(0))?;
        rows.collect()
    }

    /// Whether a part is being sent to LinkedIn now (claimed by a sender, not yet recorded), so
    /// an update waits rather than cutting it off: one cut off is dealt with when the app starts
    /// again (`fail_interrupted`, queue.rs).
    pub fn sending(&self) -> rusqlite::Result<bool> {
        self.db.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM proposals WHERE publishing_at IS NOT NULL)",
            [],
            |row| row.get(0),
        )
    }

    /// Reads a proposal's choices into it, in Claude's order.
    pub(super) fn with_choices(&self, mut proposal: Proposal) -> rusqlite::Result<Proposal> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM choices WHERE proposal_id = ?1 ORDER BY position")?;
        let rows = statement.query_map([&proposal.id], Choice::from_row)?;
        proposal.choices = rows.collect::<rusqlite::Result<_>>()?;
        Ok(proposal)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::proposals::fixtures::{comment_at, in_review};
    use crate::models::proposals::{Action, Part, Reaction, Status};

    // The ids listed under a status, and its count, which always agree.
    fn listed(db: &Database, status: Status) -> Vec<String> {
        let ids: Vec<String> = db
            .proposals()
            .in_status(status)
            .unwrap()
            .into_iter()
            .map(|proposal| proposal.id)
            .collect();
        assert_eq!(db.proposals().count(status).unwrap(), ids.len() as i64);
        ids
    }

    #[test]
    fn lists_a_post_with_a_reaction_on_its_own_and_no_comment_as_queued() {
        let db = Database::open_in_memory().unwrap();
        let like = in_review(&db, Reaction::Like, Action::None);
        let repost = in_review(&db, Reaction::Like, Action::Repost);
        let comment = in_review(&db, Reaction::Like, Action::Comment);
        for id in [&like, &repost, &comment] {
            db.proposals().plan(id, Part::Reaction, 5_000).unwrap();
        }

        // A reaction on its own and no comment: queued, whatever else (the second's repost).
        // The third has a comment to choose: in review.
        assert_eq!(listed(&db, Status::Queued), [like.clone(), repost.clone()]);
        assert_eq!(
            listed(&db, Status::Proposed),
            std::slice::from_ref(&comment)
        );

        // Turning auto-reacting off drops what was planned: back to review.
        db.proposals().unplan_all(Part::Reaction).unwrap();
        assert_eq!(listed(&db, Status::Queued), Vec::<String>::new());
        assert_eq!(listed(&db, Status::Proposed), [like, repost, comment]);
    }

    #[test]
    fn get_returns_none_for_an_unknown_id() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(db.proposals().get("nope").unwrap(), None);
    }

    #[test]
    fn remembers_the_comments_approved_for_a_lead_and_nothing_for_a_reaction_alone() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        db.proposals()
            .approve(&id, &comment_at("Congrats!", 5))
            .unwrap();
        let lead_of = |id: &str| -> String {
            db.connection()
                .query_row(
                    "SELECT activities.lead_id FROM proposals
                     JOIN activities ON activities.id = proposals.activity_id
                     WHERE proposals.id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .unwrap()
        };

        let like = in_review(&db, Reaction::Like, Action::None);
        let reaction = crate::models::proposals::Approval {
            comment: None,
            reaction_at: Some(5),
            repost_at: None,
        };
        db.proposals().approve(&like, &reaction).unwrap();

        assert_eq!(
            db.proposals().approved_for_lead(&lead_of(&id), 10).unwrap(),
            ["Congrats!"]
        );
        assert!(
            db.proposals()
                .approved_for_lead(&lead_of(&like), 10)
                .unwrap()
                .is_empty()
        );
    }
}
