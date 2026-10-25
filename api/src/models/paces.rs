//! Each member's pace (migrations/0031_paces.sql): how their LinkedIn account paces itself to
//! LinkedIn's limits (`xsocial_core::limits::Pace`), read before every send and written after
//! every limit and clean send by the publisher (src/publisher.rs). A member with no row has the
//! base pace.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::limits::{Ceiling, Pace};

use super::{Db, ms, number};

pub struct Paces<'a> {
    pub(super) db: &'a Db,
}

/// A pace as stored.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    stretch: u32,
    ceiling: Option<u32>,
    ceiling_set_at: Option<i64>,
    paused_until: Option<i64>,
    strikes: u32,
    clean: u32,
}

impl Row {
    /// The pace it stores; a ceiling with no time it was learned (which the table refuses) is
    /// read as none.
    fn pace(self) -> Pace {
        let ceiling = self
            .ceiling
            .zip(self.ceiling_set_at)
            .map(|(most, set_at)| Ceiling { most, set_at });
        Pace {
            stretch: self.stretch,
            ceiling,
            paused_until: self.paused_until,
            strikes: self.strikes,
            clean: self.clean,
        }
    }
}

impl Paces<'_> {
    /// `member`'s pace in `org`; the base pace ([`Pace::default`]) before their first limit.
    pub async fn get(&self, org: &str, member: &str) -> worker::Result<Pace> {
        let row: Option<Row> = self
            .db
            .statement(
                "SELECT stretch, ceiling, ceiling_set_at AS ceilingSetAt,
                        paused_until AS pausedUntil, strikes, clean
                 FROM paces WHERE org_id = ?1 AND member_id = ?2",
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .first(None)
            .await?;
        Ok(row.map_or_else(Pace::default, Row::pace))
    }

    /// Keeps `pace` as `member`'s in `org` at `now`, in place of the one they had. A statement,
    /// for the caller's batch: after a limit, with the queue it re-timed.
    pub fn save(
        &self,
        org: &str,
        member: &str,
        pace: &Pace,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let optional = |value: Option<i64>| value.map_or(D1Type::Null, number);
        self.db.statement(
            "INSERT INTO paces (org_id, member_id, stretch, ceiling, ceiling_set_at, paused_until,
                                strikes, clean, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (org_id, member_id) DO UPDATE SET
                 stretch = excluded.stretch, ceiling = excluded.ceiling,
                 ceiling_set_at = excluded.ceiling_set_at, paused_until = excluded.paused_until,
                 strikes = excluded.strikes, clean = excluded.clean,
                 updated_at = excluded.updated_at",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                number(i64::from(pace.stretch)),
                optional(pace.ceiling.map(|ceiling| i64::from(ceiling.most))),
                optional(pace.ceiling.map(|ceiling| ceiling.set_at)),
                optional(pace.paused_until),
                number(i64::from(pace.strikes)),
                number(i64::from(pace.clean)),
                ms(now),
            ],
        )
    }
}
