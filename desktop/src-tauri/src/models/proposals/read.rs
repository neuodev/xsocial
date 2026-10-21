//! Reading proposals: one by its id or its activity, those in one status, and how many.

use rusqlite::OptionalExtension;

use super::{Choice, Proposal, Proposals, Status};

/// A failed proposal whose activity the user settled: they chose to engage with the post on
/// their own, or not at all, rather than have it written again, so it no longer waits on
/// Writing. Over `proposals` LEFT JOIN `activities`; never NULL, so a proposal whose activity is
/// gone is not one.
const SETTLED_FAILURE: &str = "(proposals.status = 'failed' AND activities.settled_at IS NOT NULL)";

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
    /// in the order they came, and the user reads them in that order too. Failed ones whose
    /// activity the user settled are left out ([`SETTLED_FAILURE`]).
    pub fn in_status(&self, status: Status) -> rusqlite::Result<Vec<Proposal>> {
        self.select(status, None, None)
    }

    /// A page of [`Proposals::in_status`]: up to `limit` of them, from the proposal `from` on
    /// (the first when `None`), and the proposal the next page starts at; `None` after the last.
    ///
    /// Paged by a proposal rather than an offset: `from` is compared by when it was created, so
    /// pages stay steady while proposals are written and leave the status, and a `from` that has
    /// itself left it still marks where the next page starts. An unknown `from` gives an empty
    /// page. Of proposals a b c d e, limit 2: from none → [a b], next c; from c → [c d], next e;
    /// from e → [e], no next.
    pub fn page(
        &self,
        status: Status,
        from: Option<&str>,
        limit: u32,
    ) -> rusqlite::Result<(Vec<Proposal>, Option<String>)> {
        // One more than the page holds: if it comes back, it is where the next page starts.
        let mut proposals = self.select(status, from, Some(limit.saturating_add(1)))?;
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = proposals.get(size).map(|proposal| proposal.id.clone());
        proposals.truncate(size);
        Ok((proposals, next))
    }

    // The proposals in `status`, oldest first, from the proposal `from` on, at most `limit`.
    fn select(
        &self,
        status: Status,
        from: Option<&str>,
        limit: Option<u32>,
    ) -> rusqlite::Result<Vec<Proposal>> {
        let proposals = {
            let connection = self.db.connection();
            let mut statement = connection.prepare(&format!(
                "SELECT proposals.* FROM proposals
                 LEFT JOIN activities ON activities.id = proposals.activity_id
                 WHERE proposals.status = ?1 AND NOT {SETTLED_FAILURE}
                   AND (?2 IS NULL OR (proposals.created_at, proposals.rowid) >= (
                         SELECT start.created_at, start.rowid FROM proposals AS start
                         WHERE start.id = ?2))
                 ORDER BY proposals.created_at, proposals.rowid
                 LIMIT ?3"
            ))?;
            // SQLite reads a negative limit as none.
            let limit = limit.map_or(-1, i64::from);
            let rows =
                statement.query_map(rusqlite::params![status, from, limit], Proposal::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        proposals
            .into_iter()
            .map(|proposal| self.with_choices(proposal))
            .collect()
    }

    /// How many proposals are in one status, e.g. 2 being written; failed ones whose activity the
    /// user settled are left out, as from [`Proposals::in_status`].
    pub fn count(&self, status: Status) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            &format!(
                "SELECT count(*) FROM proposals
                 LEFT JOIN activities ON activities.id = proposals.activity_id
                 WHERE proposals.status = ?1 AND NOT {SETTLED_FAILURE}"
            ),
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
    fn pages_one_status_by_where_the_next_page_starts() {
        let db = Database::open_in_memory().unwrap();
        let ids: Vec<String> = (0..5).map(|_| being_written(&db)).collect();
        let page = |from: Option<&str>| -> (Vec<String>, Option<String>) {
            let (proposals, next) = db.proposals().page(Status::Writing, from, 2).unwrap();
            (
                proposals.into_iter().map(|proposal| proposal.id).collect(),
                next,
            )
        };

        let (first, next) = page(None);
        assert_eq!(
            (first.as_slice(), next.as_deref()),
            (&ids[..2], Some(ids[2].as_str()))
        );
        let (last, next) = page(Some(&ids[4]));
        assert_eq!((last.as_slice(), next), (&ids[4..], None));

        // The next page's first proposal written meanwhile: the page still starts where it was.
        db.proposals()
            .propose(&ids[2], &[written("a", true)])
            .unwrap();
        let (second, _) = page(Some(&ids[2]));
        assert_eq!(second, &ids[3..5]);

        assert_eq!(page(Some("nope")), (Vec::new(), None));
    }

    #[test]
    fn get_returns_none_for_an_unknown_id() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(db.proposals().get("nope").unwrap(), None);
    }
}
