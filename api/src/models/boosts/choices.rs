//! What members chose of each publication's boost (migrations/0062_boosts.sql; docs/advocacy.md,
//! §4): whether it is boosted at all (`boosts`), and which advocates' parts it leaves out
//! (`boost_skips`). src/boosts.rs decides what a choice may be and plans the boost by it; this
//! module only reads and writes them.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::engagements::Part;

use crate::models::{Db, json, ms};

pub struct BoostChoices<'a> {
    pub(in crate::models) db: &'a Db,
}

/// An advocate's part a publication leaves out. In JSON: `{ "advocateId": "…", "part":
/// "repost" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Skip {
    pub advocate_id: String,
    pub part: Part,
}

/// What members chose of one publication's boost: whether it is boosted, `None` while nobody
/// chose (the org's default holds), and the parts it leaves out.
pub struct BoostChoice {
    pub boosted: Option<bool>,
    pub skips: Vec<Skip>,
}

/// A choice to write over a publication's whole: whether it is boosted, the parts it leaves out
/// (any before them dropped), and who chose it, when.
pub struct BoostChoiceToSave<'a> {
    pub publication: &'a str,
    pub boosted: bool,
    pub skips: &'a [Skip],
    pub by: &'a str,
    pub now: i64,
}

/// One part to leave out of a publication, on top of those it leaves out already, and who left
/// it out, when.
pub struct SkipToAdd<'a> {
    pub publication: &'a str,
    pub skip: &'a Skip,
    pub by: &'a str,
    pub now: i64,
}

/// `boosts.boosted` as D1 answers it: 1 or 0.
#[derive(Deserialize)]
struct BoostedRow {
    boosted: i64,
}

impl BoostChoices<'_> {
    /// What members chose of `org`'s publication `publication`'s boost; nothing chosen (`boosted`
    /// `None`, no skips) for one nobody chose for.
    pub async fn find_choice(&self, org: &str, publication: &str) -> worker::Result<BoostChoice> {
        let boosted_statement = self.db.statement(
            "SELECT boosted FROM boosts WHERE org_id = ?1 AND publication_id = ?2",
            &[D1Type::Text(org), D1Type::Text(publication)],
        )?;
        // Ordered as the boost's rows are read, by advocate, then by part.
        let skips_statement = self.db.statement(
            "SELECT advocate_id AS advocateId, part FROM boost_skips
             WHERE org_id = ?1 AND publication_id = ?2
             ORDER BY advocate_id, part",
            &[D1Type::Text(org), D1Type::Text(publication)],
        )?;
        let (boosted_rows, skips): (Vec<BoostedRow>, Vec<Skip>) = futures_util::future::try_join(
            async { boosted_statement.all().await?.results() },
            async { skips_statement.all().await?.results() },
        )
        .await?;
        Ok(BoostChoice {
            boosted: boosted_rows.first().map(|row| row.boosted == 1),
            skips,
        })
    }

    /// Writes `choice` over `org`'s choice for its publication, in one batch: whether it is
    /// boosted, and exactly its skips. A skip naming no advocate of `org`'s is left out.
    pub async fn save_choice(
        &self,
        org: &str,
        choice: &BoostChoiceToSave<'_>,
    ) -> worker::Result<()> {
        let boosted_statement = self.db.statement(
            "INSERT INTO boosts (org_id, publication_id, boosted, updated_by, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (org_id, publication_id)
             DO UPDATE SET boosted = excluded.boosted, updated_by = excluded.updated_by,
                           updated_at = excluded.updated_at",
            &[
                D1Type::Text(org),
                D1Type::Text(choice.publication),
                D1Type::Integer(i32::from(choice.boosted)),
                D1Type::Text(choice.by),
                ms(choice.now),
            ],
        )?;
        let clear_statement = self.db.statement(
            "DELETE FROM boost_skips WHERE org_id = ?1 AND publication_id = ?2",
            &[D1Type::Text(org), D1Type::Text(choice.publication)],
        )?;
        // One JSON array for all of them: `[{ "advocateId": "…", "part": "repost" }]`; one named
        // twice is kept once. `WHERE … EXISTS` keeps to `org`'s advocates.
        let skips_json = json(choice.skips)?;
        let skips_statement = self.db.statement(
            "INSERT INTO boost_skips
                 (org_id, publication_id, advocate_id, part, created_by, created_at)
             SELECT ?1, ?2, json_extract(value, '$.advocateId'), json_extract(value, '$.part'),
                    ?4, ?5
             FROM json_each(?3)
             WHERE EXISTS (SELECT 1 FROM advocates
                           WHERE advocates.org_id = ?1
                             AND advocates.id = json_extract(value, '$.advocateId'))
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(org),
                D1Type::Text(choice.publication),
                D1Type::Text(&skips_json),
                D1Type::Text(choice.by),
                ms(choice.now),
            ],
        )?;
        self.db
            .batch(vec![boosted_statement, clear_statement, skips_statement])
            .await
    }

    /// The statement leaving `skip_to_add`'s part out of its publication in `org`, for a batch
    /// or to run alone; one left out already stays as it was.
    pub fn add_skip(
        &self,
        org: &str,
        skip_to_add: &SkipToAdd<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO boost_skips
                 (org_id, publication_id, advocate_id, part, created_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(org),
                D1Type::Text(skip_to_add.publication),
                D1Type::Text(&skip_to_add.skip.advocate_id),
                D1Type::Text(skip_to_add.skip.part.as_str()),
                D1Type::Text(skip_to_add.by),
                ms(skip_to_add.now),
            ],
        )
    }

    /// Forgets every choice made for `org`'s publication `publication`: it was deleted.
    pub async fn remove(&self, org: &str, publication: &str) -> worker::Result<()> {
        let boosted_statement = self.db.statement(
            "DELETE FROM boosts WHERE org_id = ?1 AND publication_id = ?2",
            &[D1Type::Text(org), D1Type::Text(publication)],
        )?;
        let skips_statement = self.db.statement(
            "DELETE FROM boost_skips WHERE org_id = ?1 AND publication_id = ?2",
            &[D1Type::Text(org), D1Type::Text(publication)],
        )?;
        self.db
            .batch(vec![boosted_statement, skips_statement])
            .await
    }
}
