//! Reads each lead's moves from one stage to another (the `stage_changes` table), which
//! stage.rs writes as it saves a stage. A lead moves a handful of times in its life, so its
//! history is read whole, never paged. Analytics read the moves of a member's leads over a period
//! counted, as the stage each was in when it began against the stage it is in now.

use serde::{Deserialize, Serialize};
use worker::D1Type;
use xsocial_core::ids::{LeadId, Membership, OrgId};
use xsocial_core::stages::stage::Stage;

use crate::models::{Db, ms};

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

/// How many of a member's leads were in one stage when a period began and are in another (or the
/// same) now: one band of Analytics' stage flow.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageMoveCount {
    /// The stage they were in when the period began; `None` for leads with none yet then (added
    /// since, or decided only since).
    pub from_stage: Option<Stage>,
    /// The stage they are in now.
    pub to_stage: Stage,
    /// How many leads.
    pub leads: i64,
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

    /// Counts the moves of `member`'s leads on the list (archived ones too) since `since`, in
    /// milliseconds: for each pair of the stage a lead was in at `since` and the stage it is in
    /// now, how many leads, those that stayed included. A lead's stage at `since` is the stage
    /// its last move before then entered; a lead never decided yet is left out.
    ///
    /// For example, Jane warming on Oct 1 and warm now, Sara warm since Sep 20, and Omar added on
    /// Oct 10 and new now, since Oct 5: `[warming → warm: 1, warm → warm: 1, none → new: 1]`.
    pub async fn count_stage_moves(
        &self,
        member: &Membership,
        since: i64,
    ) -> worker::Result<Vec<StageMoveCount>> {
        self.db
            .statement(
                // Each lead's moves before `since`, the latest numbered 1, give its stage then.
                "WITH stage_then AS (
                     SELECT lead_id, to_stage,
                            ROW_NUMBER() OVER (
                                PARTITION BY lead_id ORDER BY changed_at DESC, rowid DESC
                            ) AS recency
                     FROM stage_changes
                     WHERE org_id = ?1 AND changed_at < ?3
                 )
                 SELECT stage_then.to_stage AS fromStage, stages.stage AS toStage,
                        COUNT(*) AS leads
                 FROM leads
                 JOIN stages ON stages.org_id = leads.org_id AND stages.lead_id = leads.id
                 LEFT JOIN stage_then
                     ON stage_then.lead_id = leads.id AND stage_then.recency = 1
                 WHERE leads.org_id = ?1 AND leads.owner_id = ?2 AND leads.removed_at IS NULL
                 GROUP BY stage_then.to_stage, stages.stage",
                &[
                    D1Type::Text(member.org.as_str()),
                    D1Type::Text(member.member.as_str()),
                    ms(since),
                ],
            )?
            .all()
            .await?
            .results()
    }
}
