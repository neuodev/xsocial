//! Reading proposals: one by its id or its activity, those in one status, and how many.

use rusqlite::OptionalExtension;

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

    /// The proposal answering an activity, with its choices; `None` when it has none (an
    /// activity found before proposals existed).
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

    /// How many proposals are in one status, e.g. 2 being written.
    pub fn count(&self, status: Status) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            "SELECT count(*) FROM proposals WHERE status = ?1",
            [status],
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
    use crate::models::proposals::Status;
    use crate::models::proposals::fixtures::{being_written, written};

    #[test]
    fn lists_and_counts_the_proposals_in_one_status_oldest_first() {
        let db = Database::open_in_memory().unwrap();
        let first = being_written(&db);
        let second = being_written(&db);
        db.proposals()
            .propose(&second, &[written("a", true)])
            .unwrap();

        let ids = |status: Status| -> Vec<String> {
            db.proposals()
                .in_status(status)
                .unwrap()
                .into_iter()
                .map(|proposal| proposal.id)
                .collect()
        };
        assert_eq!(ids(Status::Writing), [first]);
        assert_eq!(ids(Status::Written), [second]);
        assert_eq!(db.proposals().count(Status::Written).unwrap(), 1);
        assert_eq!(db.proposals().count(Status::Failed).unwrap(), 0);
    }

    #[test]
    fn get_returns_none_for_an_unknown_id() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(db.proposals().get("nope").unwrap(), None);
    }
}
