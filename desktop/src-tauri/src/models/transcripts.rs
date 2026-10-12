//! What Claude was given and did while writing a proposal, as JSON (its shape in
//! src/engagement.rs, `transcript`): one per proposal, the latest writing's.

use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use crate::db::{Database, now};

pub struct Transcripts<'a> {
    db: &'a Database,
}

impl<'a> Transcripts<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Keeps the transcript of a proposal's writing, in place of any it had: a retried proposal
    /// keeps only its latest.
    pub fn save(&self, proposal_id: &str, body: &Value) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "INSERT INTO transcripts (proposal_id, body, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (proposal_id) DO UPDATE
             SET body = excluded.body, created_at = excluded.created_at",
            params![proposal_id, body.to_string(), now()],
        )?;
        Ok(())
    }

    /// A proposal's transcript; `None` when it has none: not written yet, or written before
    /// transcripts were kept.
    pub fn get(&self, proposal_id: &str) -> rusqlite::Result<Option<Value>> {
        let body: Option<String> = self
            .db
            .connection()
            .query_row(
                "SELECT body FROM transcripts WHERE proposal_id = ?1",
                [proposal_id],
                |row| row.get(0),
            )
            .optional()?;
        // The column's CHECK keeps it valid JSON.
        body.map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::db::Database;
    use crate::models::activities::{Found, Kind as ActivityKind};
    use crate::models::proposals::Kind;

    // A database with one proposal, for a lead's post; returns its id.
    fn with_proposal(db: &Database) -> String {
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let run = db.runs().start(None).unwrap();
        let scrape = db
            .scrapes()
            .start(&run.id, &lead.id, crate::models::scrapes::Source::Posts)
            .unwrap();
        let post = Found {
            kind: ActivityKind::Post,
            external_id: "1".to_string(),
            url: "https://www.linkedin.com/posts/1".to_string(),
            text: Some("We're hiring!".to_string()),
            occurred_at: Some(1),
            target: None,
            engagement: None,
            raw: "{}".to_string(),
        };
        db.activities()
            .record(&lead.id, &scrape.id, &[post])
            .unwrap();
        let activity: String = db
            .connection()
            .query_row("SELECT id FROM activities", [], |row| row.get(0))
            .unwrap();
        db.proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap()
            .id
    }

    #[test]
    fn keeps_only_the_latest_transcript_of_a_proposal() {
        let db = Database::open_in_memory().unwrap();
        let proposal = with_proposal(&db);
        assert_eq!(db.transcripts().get(&proposal).unwrap(), None);

        let first = json!({ "attempts": [{ "outcome": "failed" }] });
        db.transcripts().save(&proposal, &first).unwrap();
        assert_eq!(db.transcripts().get(&proposal).unwrap(), Some(first));

        // Retried: the new writing replaces it.
        let retried = json!({ "attempts": [{ "outcome": "accepted" }] });
        db.transcripts().save(&proposal, &retried).unwrap();
        assert_eq!(db.transcripts().get(&proposal).unwrap(), Some(retried));
    }
}
