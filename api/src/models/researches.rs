//! The profiles the org's members researched on Apify, a lead or anyone, with what each asked
//! for and cost: what the usage chart shows beside the runs. The research itself runs on the
//! member's desktop with the org's Apify token; it reports here as it ends. See
//! migrations/0009_usage.sql.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, ms};

pub struct Researches<'a> {
    pub(super) db: &'a Db,
}

/// A research, as the desktop's `Research`, with who ran it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Research {
    pub id: String,
    pub member_id: String,
    /// "https://www.linkedin.com/in/jane-doe".
    pub profile_url: String,
    pub details: bool,
    pub posts: u32,
    pub comments: u32,
    pub returned: u32,
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    member_id: String,
    profile_url: String,
    details: i64,
    posts: u32,
    comments: u32,
    returned: u32,
    cost_usd: Option<f64>,
    created_at: i64,
}

impl Researches<'_> {
    /// Records `research` in `org`, dated `now`.
    pub async fn add(&self, org: &str, research: &Research, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO researches (id, org_id, member_id, profile_url, details, posts,
                                         comments, returned, cost_usd, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                &[
                    D1Type::Text(&research.id),
                    D1Type::Text(org),
                    D1Type::Text(&research.member_id),
                    D1Type::Text(&research.profile_url),
                    D1Type::Integer(i32::from(research.details)),
                    D1Type::Real(f64::from(research.posts)),
                    D1Type::Real(f64::from(research.comments)),
                    D1Type::Real(f64::from(research.returned)),
                    research.cost_usd.map_or(D1Type::Null, D1Type::Real),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// `org`'s researches since `since`, the oldest first.
    pub async fn since(&self, org: &str, since: i64) -> worker::Result<Vec<Research>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT id, member_id AS memberId, profile_url AS profileUrl, details, posts,
                        comments, returned, cost_usd AS costUsd, created_at AS createdAt
                 FROM researches WHERE org_id = ?1 AND created_at >= ?2
                 ORDER BY created_at, id",
                &[D1Type::Text(org), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| Research {
                id: row.id,
                member_id: row.member_id,
                profile_url: row.profile_url,
                details: row.details == 1,
                posts: row.posts,
                comments: row.comments,
                returned: row.returned,
                cost_usd: row.cost_usd,
                created_at: row.created_at,
            })
            .collect())
    }
}
