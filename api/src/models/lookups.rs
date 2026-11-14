//! The companies the org's members looked up on HarvestAPI, each time, with what it cost: what
//! the usage chart shows beside the runs and the research. The look-up runs on the member's
//! desktop with the org's Apify token, and reports its cost with what it found
//! (companies.rs, `look_up`). See migrations/0054_lookups.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, ms};

pub struct Lookups<'a> {
    pub(super) db: &'a Db,
}

/// One look-up of a company, as the desktop's `Lookup` reads it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    pub id: String,
    pub member_id: String,
    /// "https://www.linkedin.com/company/neuodev".
    pub linkedin_url: String,
    /// What Apify charged for it, in US dollars.
    pub cost_usd: f64,
    pub created_at: i64,
}

impl Lookups<'_> {
    /// Records `lookup` in `org`.
    pub async fn add(&self, org: &str, lookup: &Lookup) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO company_lookups (id, org_id, member_id, linkedin_url, cost_usd,
                                              created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                &[
                    D1Type::Text(&lookup.id),
                    D1Type::Text(org),
                    D1Type::Text(&lookup.member_id),
                    D1Type::Text(&lookup.linkedin_url),
                    D1Type::Real(lookup.cost_usd),
                    ms(lookup.created_at),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// `org`'s look-ups since `since`, the oldest first.
    pub async fn since(&self, org: &str, since: i64) -> worker::Result<Vec<Lookup>> {
        self.db
            .statement(
                "SELECT id, member_id AS memberId, linkedin_url AS linkedinUrl,
                        cost_usd AS costUsd, created_at AS createdAt
                 FROM company_lookups WHERE org_id = ?1 AND created_at >= ?2
                 ORDER BY created_at, id",
                &[D1Type::Text(org), ms(since)],
            )?
            .all()
            .await?
            .results()
    }
}
