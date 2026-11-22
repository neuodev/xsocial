//! Reads and saves the limits an org set for each LinkedIn plan (the `visit_limits` table).
//!
//! An org has at most one row per plan. A plan with no row uses core's starting limits
//! (`compute_default_limits`), which `choose_visit_limits` fills in: nothing here decides a
//! limit, it only stores what an admin set.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::OrgId;
use xsocial_core::visits::{LinkedinPlan, PlanLimits, VisitLimits};

use crate::models::{Db, ms};

/// The queries on the `visit_limits` table, reached as `db.visit_limits()`.
pub struct VisitLimitTable<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A `visit_limits` row as D1 returns it, before it becomes core's [`PlanLimits`].
#[derive(Deserialize)]
struct LimitRow {
    plan: LinkedinPlan,
    day: Option<u32>,
    week: Option<u32>,
    month: Option<u32>,
}

/// Turns a limit into the value D1 stores for it: a number, or null for no limit.
fn bind_limit(limit: Option<u32>) -> D1Type<'static> {
    limit.map_or(D1Type::Null, |profiles| D1Type::Real(f64::from(profiles)))
}

impl VisitLimitTable<'_> {
    /// Reads the limits `org` set, one entry per plan it changed, in no particular order. A
    /// plan the org never changed has no entry.
    pub async fn read_all(&self, org: &OrgId) -> worker::Result<Vec<PlanLimits>> {
        let limit_rows: Vec<LimitRow> = self
            .db
            .statement(
                "SELECT plan, day, week, month FROM visit_limits WHERE org_id = ?1",
                &[D1Type::Text(org.as_str())],
            )?
            .all()
            .await?
            .results()?;
        Ok(limit_rows
            .into_iter()
            .map(|limit_row| PlanLimits {
                plan: limit_row.plan,
                limits: VisitLimits {
                    day: limit_row.day,
                    week: limit_row.week,
                    month: limit_row.month,
                },
            })
            .collect())
    }

    /// Prepares the statement that saves `plan_limits` as `org`'s limits for that plan,
    /// changed at `now`, replacing any it had. The caller checks them first (core's
    /// `check_visit_limits`).
    pub fn prepare_set(
        &self,
        org: &OrgId,
        plan_limits: &PlanLimits,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let limits = &plan_limits.limits;
        self.db.statement(
            "INSERT INTO visit_limits (org_id, plan, day, week, month, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (org_id, plan) DO UPDATE SET
                 day = excluded.day, week = excluded.week, month = excluded.month,
                 updated_at = excluded.updated_at",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(plan_limits.plan.as_str()),
                bind_limit(limits.day),
                bind_limit(limits.week),
                bind_limit(limits.month),
                ms(now),
            ],
        )
    }
}
