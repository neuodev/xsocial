//! Reading proposals: one by its id or its activity, those in one status, and the counts and
//! history the rest of the app asks for.

use rusqlite::{OptionalExtension, params};

use super::{Choice, Proposal, Proposals, Status};

impl Proposals<'_> {
    /// The proposal with this id, with its choices; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Proposal>> {
        let proposal = self
            .db
            .connection()
            .query_row(
                "SELECT * FROM proposals WHERE id = ?1",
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
                "SELECT * FROM proposals WHERE activity_id = ?1",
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
            let mut statement = connection
                .prepare("SELECT * FROM proposals WHERE status = ?1 ORDER BY created_at, rowid")?;
            let rows = statement.query_map([status], Proposal::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        proposals
            .into_iter()
            .map(|proposal| self.with_choices(proposal))
            .collect()
    }

    /// How many proposals are in one status, e.g. 4 waiting for the user's review: the counts
    /// on the Proposals screen's pills.
    pub fn count(&self, status: Status) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            "SELECT count(*) FROM proposals WHERE status = ?1",
            [status],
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
    use crate::models::proposals::{Action, Reaction};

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
