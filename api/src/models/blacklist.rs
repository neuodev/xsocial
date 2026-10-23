//! Profiles an org never adds as leads, whoever pastes them: a colleague, a competitor, oneself.
//! See migrations/0002_leads.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::leads::NewLead;
use super::{Db, changes, ms};

pub struct Blacklist<'a> {
    pub(super) db: &'a Db,
}

/// A blacklisted profile.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blacklisted {
    pub id: String,
    /// Always canonical (packages/core, leads::canonical_url).
    pub linkedin_url: String,
    pub created_at: i64,
}

impl Blacklist<'_> {
    /// `org`'s blacklisted profiles, the latest first.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Blacklisted>> {
        self.db
            .statement(
                "SELECT id, linkedin_url AS linkedinUrl, created_at AS createdAt FROM blacklist
                 WHERE org_id = ?1 ORDER BY created_at DESC, id",
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Blacklists in `org`, by `by`, at `now`, the canonical profiles of `new`, in one
    /// statement, and answers them in the order given; one blacklisted already stays as it was.
    pub async fn add_all(
        &self,
        org: &str,
        by: &str,
        new: &[NewLead],
        now: i64,
    ) -> worker::Result<Vec<Blacklisted>> {
        let rows = serde_json::to_string(new)
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        let added: Vec<Blacklisted> = self
            .db
            .statement(
                "INSERT INTO blacklist (id, org_id, linkedin_url, created_by, created_at)
                 SELECT value ->> 'id', ?1, value ->> 'url', ?2, ?3 FROM json_each(?4) WHERE true
                 ON CONFLICT (org_id, linkedin_url) DO UPDATE SET linkedin_url = excluded.linkedin_url
                 RETURNING id, linkedin_url AS linkedinUrl, created_at AS createdAt",
                &[
                    D1Type::Text(org),
                    D1Type::Text(by),
                    ms(now),
                    D1Type::Text(&rows),
                ],
            )?
            .all()
            .await?
            .results()?;
        Ok(new
            .iter()
            .filter_map(|lead| added.iter().find(|row| row.linkedin_url == lead.url))
            .map(Blacklisted::clone)
            .collect())
    }

    /// Which of the canonical profiles `urls` are blacklisted in `org`.
    pub async fn blacklisted_of(&self, org: &str, urls: &[String]) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Url {
            url: String,
        }
        let list = serde_json::to_string(urls)
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        let blacklisted: Vec<Url> = self
            .db
            .statement(
                "SELECT linkedin_url AS url FROM blacklist
                 WHERE org_id = ?1 AND linkedin_url IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org), D1Type::Text(&list)],
            )?
            .all()
            .await?
            .results()?;
        Ok(blacklisted.into_iter().map(|row| row.url).collect())
    }

    /// Takes the canonical profile `url` off `org`'s blacklist; whether it was on it.
    pub async fn remove(&self, org: &str, url: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM blacklist WHERE org_id = ?1 AND linkedin_url = ?2",
                &[D1Type::Text(org), D1Type::Text(url)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
