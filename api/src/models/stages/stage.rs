//! Saves and reads each lead's stage (the `stages` table), and writes every move from one stage
//! to another (`stage_changes`) as the stage is saved.
//!
//! Saving takes any number of leads in two statements, run in one batch in this order:
//!
//! 1. a change for each lead whose stage moved, from the one stored (none, for its first);
//! 2. the stage itself, its `since` kept when the stage did not move, `now` when it did.
//!
//! The change is written first, as it reads the stage stored before the second replaces it.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{LeadId, OrgId};
use xsocial_core::stages::reason::Reason;
use xsocial_core::stages::stage::Stage;

use crate::models::{Db, json, ms};

/// The queries on the `stages` table, reached as `db.stages()`.
pub struct Stages<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A lead's stage to save, as decided by core's rule.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageToSave {
    pub lead_id: LeadId,
    /// The id its change takes, should its stage have moved: a new UUID.
    pub change_id: String,
    pub stage: Stage,
    /// Why, as core's `Reason` in JSON.
    pub reason: String,
}

/// A lead's stage as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredStage {
    pub stage: Stage,
    pub reason: Reason,
    /// When the lead entered this stage, in milliseconds.
    pub since: i64,
    /// When the stage was last decided, in milliseconds.
    pub computed_at: i64,
}

/// How many of an org's leads one stage holds, and how many of them the runs checked since a
/// moment ([`Stages::count_checked_leads_by_stage`]): coverage's counts by stage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageCoverage {
    pub stage: Stage,
    pub leads: i64,
    pub checked: i64,
}

/// A `stages` row as D1 returns it, before it becomes a [`StoredStage`].
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StageRow {
    stage: Stage,
    /// Core's `Reason` in JSON.
    reason: String,
    since: i64,
    computed_at: i64,
}

impl Stages<'_> {
    /// Prepares the statement writing, at `now`, a change for each lead of `staged` whose stage
    /// is not the one stored: from it, or from none for a lead with no stage yet. Run it before
    /// [`Stages::prepare_save_stages`], in the same batch; the rows it changed are the leads
    /// whose stage moved.
    pub fn prepare_record_changes(
        &self,
        org: &OrgId,
        staged: &[StageToSave],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let staged_rows = json(staged)?;
        self.db.statement(
            "INSERT INTO stage_changes (id, org_id, lead_id, from_stage, to_stage, changed_at)
             SELECT staged.value ->> 'changeId', ?1, staged.value ->> 'leadId', stages.stage,
                    staged.value ->> 'stage', ?3
             FROM json_each(?2) AS staged
             LEFT JOIN stages ON stages.org_id = ?1
                             AND stages.lead_id = staged.value ->> 'leadId'
             WHERE stages.stage IS NOT staged.value ->> 'stage'",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(&staged_rows),
                ms(now),
            ],
        )
    }

    /// Prepares the statement saving the stage of each lead of `staged`, decided at `now`: a
    /// stage that did not move keeps its `since`, a new one starts at `now`.
    ///
    /// For example, a lead warm since Monday, decided warm again on Friday with a new reason,
    /// stays warm since Monday; decided warming, it is warming since Friday.
    pub fn prepare_save_stages(
        &self,
        org: &OrgId,
        staged: &[StageToSave],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let staged_rows = json(staged)?;
        // "WHERE true" lets SQLite tell the upsert's ON CONFLICT from a join's ON.
        self.db.statement(
            "INSERT INTO stages (org_id, lead_id, stage, reason, since, computed_at)
             SELECT ?1, value ->> 'leadId', value ->> 'stage', value ->> 'reason', ?3, ?3
             FROM json_each(?2) WHERE true
             ON CONFLICT (org_id, lead_id) DO UPDATE SET
                 since = CASE WHEN stages.stage = excluded.stage THEN stages.since
                              ELSE excluded.since END,
                 stage = excluded.stage,
                 reason = excluded.reason,
                 computed_at = excluded.computed_at",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(&staged_rows),
                ms(now),
            ],
        )
    }

    /// Finds `org`'s leads, on the list or archived, whose stage is older than what it is
    /// decided from, in one query: never decided, or decided before the lead last changed (its
    /// archive, its owner, its details), before one of its owner's engagements on its activities
    /// was made or taken back, before a response to one of those engagements, a view of the
    /// owner's profile, or a reading of a member's connection with it. Each lookup reads only
    /// the owner's, by an index: the replies and the reactions apart, each by its own partial
    /// index (`responses_reply`, `responses_reaction`).
    ///
    /// For example, Sara decided at 10:00 and commented on by her owner at 10:05 is found; Omar
    /// decided at 10:00, with nothing new since, is not. A deleted engagement leaves nothing to
    /// find: the daily sweep catches it.
    pub async fn find_stale_lead_ids(&self, org: &OrgId) -> worker::Result<Vec<LeadId>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct StaleLeadRow {
            lead_id: LeadId,
        }
        let stale_rows: Vec<StaleLeadRow> = self
            .db
            .statement(
                "SELECT leads.id AS leadId FROM leads
                 LEFT JOIN stages ON stages.org_id = leads.org_id AND stages.lead_id = leads.id
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                   AND (stages.computed_at IS NULL
                        OR leads.updated_at > stages.computed_at
                        OR EXISTS (
                            SELECT 1 FROM activities
                            JOIN engagements ON engagements.activity_id = activities.id
                                            AND engagements.member_id = leads.owner_id
                            WHERE activities.lead_id = leads.id
                              AND (engagements.created_at > stages.computed_at
                                   OR engagements.undone_at > stages.computed_at))
                        OR EXISTS (
                            SELECT 1 FROM activities
                            JOIN engagements ON engagements.activity_id = activities.id
                                            AND engagements.member_id = leads.owner_id
                            JOIN responses ON responses.engagement_id = engagements.id
                                          AND responses.part = 'reply'
                            WHERE activities.lead_id = leads.id
                              AND responses.created_at > stages.computed_at)
                        OR EXISTS (
                            SELECT 1 FROM activities
                            JOIN engagements ON engagements.activity_id = activities.id
                                            AND engagements.member_id = leads.owner_id
                            JOIN responses ON responses.engagement_id = engagements.id
                                          AND responses.part = 'reaction'
                            WHERE activities.lead_id = leads.id
                              AND responses.created_at > stages.computed_at)
                        OR EXISTS (
                            SELECT 1 FROM profile_views
                            WHERE profile_views.member_id = leads.owner_id
                              AND profile_views.lead_id = leads.id
                              AND profile_views.created_at > stages.computed_at)
                        OR EXISTS (
                            SELECT 1 FROM connections
                            WHERE connections.org_id = leads.org_id
                              AND connections.lead_id = leads.id
                              AND connections.updated_at > stages.computed_at))",
                &[D1Type::Text(org.as_str())],
            )?
            .all()
            .await?
            .results()?;
        Ok(stale_rows
            .into_iter()
            .map(|stale_row| stale_row.lead_id)
            .collect())
    }

    /// Counts `org`'s leads on the list (archived ones too) in each stage now, and how many of
    /// them the runs checked since `since`, in milliseconds: how far the budget reaches each
    /// stage (docs/warm.md, §7). Only the stages holding a lead are answered, in no order.
    ///
    /// For example, 40 warm leads of which 31 were checked this week, and 900 cold of which 12:
    /// `[{ stage: warm, leads: 40, checked: 31 }, { stage: cold, leads: 900, checked: 12 }]`.
    pub async fn count_checked_leads_by_stage(
        &self,
        org: &OrgId,
        since: i64,
    ) -> worker::Result<Vec<StageCoverage>> {
        self.db
            .statement(
                // The leads checked since then, each once however many checks it had.
                "WITH checked_leads AS (
                     SELECT DISTINCT lead_id FROM scrapes
                     WHERE org_id = ?1 AND started_at >= ?2
                 )
                 SELECT stages.stage, COUNT(*) AS leads,
                        COUNT(checked_leads.lead_id) AS checked
                 FROM leads
                 JOIN stages ON stages.org_id = leads.org_id AND stages.lead_id = leads.id
                 LEFT JOIN checked_leads ON checked_leads.lead_id = leads.id
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                 GROUP BY stages.stage",
                &[D1Type::Text(org.as_str()), ms(since)],
            )?
            .all()
            .await?
            .results()
    }

    /// Checks whether any of `org`'s leads, on the list or archived, has never had its stage
    /// decided: one added before stages existed, or since the last refresh.
    pub async fn has_undecided_leads(&self, org: &OrgId) -> worker::Result<bool> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct UndecidedRow {
            /// 1 when one is, 0 when none is.
            has_undecided: i64,
        }
        let undecided_row: Option<UndecidedRow> = self
            .db
            .statement(
                "SELECT EXISTS (
                     SELECT 1 FROM leads
                     LEFT JOIN stages ON stages.org_id = leads.org_id
                                     AND stages.lead_id = leads.id
                     WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                       AND stages.lead_id IS NULL) AS hasUndecided",
                &[D1Type::Text(org.as_str())],
            )?
            .first(None)
            .await?;
        Ok(undecided_row.is_some_and(|row| row.has_undecided == 1))
    }

    /// Reads when the oldest stage of `org`'s leads, on the list or archived, was decided, in
    /// milliseconds; `None` when the org has no such lead. A lead never decided is the oldest,
    /// at 0: the sweep's to fill.
    pub async fn read_oldest_decided_at(&self, org: &OrgId) -> worker::Result<Option<i64>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OldestRow {
            oldest_decided_at: Option<i64>,
        }
        let oldest_row: Option<OldestRow> = self
            .db
            .statement(
                "SELECT min(coalesce(stages.computed_at, 0)) AS oldestDecidedAt FROM leads
                 LEFT JOIN stages ON stages.org_id = leads.org_id AND stages.lead_id = leads.id
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL",
                &[D1Type::Text(org.as_str())],
            )?
            .first(None)
            .await?;
        Ok(oldest_row.and_then(|row| row.oldest_decided_at))
    }

    /// Reads `org`'s lead `lead`'s stage; `None` before it was first decided.
    pub async fn read_lead_stage(
        &self,
        org: &OrgId,
        lead: &LeadId,
    ) -> worker::Result<Option<StoredStage>> {
        let stage_row: Option<StageRow> = self
            .db
            .statement(
                "SELECT stage, reason, since, computed_at AS computedAt
                 FROM stages WHERE org_id = ?1 AND lead_id = ?2",
                &[D1Type::Text(org.as_str()), D1Type::Text(lead.as_str())],
            )?
            .first(None)
            .await?;
        stage_row.map(parse_stage_row).transpose()
    }
}

// Parses a stored stage's reason from its JSON. A reason that does not parse was written by no
// version of the API, so it is an error, not a refusal.
fn parse_stage_row(row: StageRow) -> worker::Result<StoredStage> {
    let reason = serde_json::from_str(&row.reason)
        .map_err(|error| worker::Error::RustError(format!("a stage's reason: {error}")))?;
    Ok(StoredStage {
        stage: row.stage,
        reason,
        since: row.since,
        computed_at: row.computed_at,
    })
}
