//! Reads each lead's moves from one stage to another (the `stage_changes` table), which
//! stage.rs writes as it saves a stage. A lead moves a handful of times in its life, so its
//! history is read whole, never paged.

use serde::{Deserialize, Serialize};
use worker::D1Type;
use xsocial_core::ids::{LeadId, OrgId};
use xsocial_core::stages::stage::Stage;

use crate::models::Db;

/// The queries on the `stage_changes` table, reached as `db.stage_history()`.
pub struct StageHistory<'a> {
    pub(in crate::models) db: &'a Db,
}

/// One move of a lead's from one stage to another.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageChange {
    /// The stage it left; `None` for its first.
    pub from_stage: Option<Stage>,
    /// The stage it entered.
    pub to_stage: Stage,
    /// When, in milliseconds.
    pub changed_at: i64,
}

impl StageHistory<'_> {
    /// Lists `org`'s lead `lead`'s moves between stages, the oldest first: `[none → new, new →
    /// warming, warming → warm]`.
    pub async fn list_lead_stage_changes(
        &self,
        org: &OrgId,
        lead: &LeadId,
    ) -> worker::Result<Vec<StageChange>> {
        self.db
            .statement(
                "SELECT from_stage AS fromStage, to_stage AS toStage, changed_at AS changedAt
                 FROM stage_changes
                 WHERE org_id = ?1 AND lead_id = ?2
                 ORDER BY changed_at, rowid",
                &[D1Type::Text(org.as_str()), D1Type::Text(lead.as_str())],
            )?
            .all()
            .await?
            .results()
    }
}
