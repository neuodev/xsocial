//! Decides and saves the stage of an org's leads: reads how each lead and its owner stand
//! (models/stages/relationship.rs), decides its stage by the org's stage settings with core's
//! `decide_stage`, and saves it, writing a change for each lead whose stage moved
//! (models/stages/stage.rs).
//!
//! It runs for the leads written after a write that moves a stage itself (a connection, a mark);
//! for the org's stale leads after any other write that may (lib.rs, after the answer: an
//! engagement, a response, a profile view, an archive, a new owner, a lead added); and in the
//! cron's sweep every 10 minutes (lib.rs, `scheduled`): the stale leads, which also catches the
//! publisher's engagements, and every lead once a day, which catches what time alone moves: a
//! window running out, an invitation turning 30 days old.

use xsocial_core::ids::OrgId;
use xsocial_core::stages::rule::StageRule;
use xsocial_core::stages::staged::decide_stage;

use crate::models::stages::relationship::{LeadRelationship, LeadSelection};
use crate::models::stages::stage::StageToSave;
use crate::models::{Db, changes};
use crate::random;

/// The most leads one pair of statements saves the stages of: each lead is about 250 bytes of
/// JSON, so 200 bind about 50 KB, well within what D1 takes in one statement.
const MAX_LEADS_A_SAVE: usize = 200;

/// The leads of an org whose stages to refresh.
pub struct LeadsToRefresh<'a> {
    pub org: &'a OrgId,
    pub selection: LeadSelection<'a>,
}

/// Refreshes the stages of `leads` at `now`, in milliseconds, and answers how many moved to
/// another stage (a lead's first stage counts as a move). Each batch of [`MAX_LEADS_A_SAVE`]
/// leads is saved whole or not at all.
pub async fn refresh_stages(
    db: &Db,
    leads: &LeadsToRefresh<'_>,
    now: i64,
) -> worker::Result<usize> {
    let settings = db.settings().read_org(leads.org).await?;
    let relationships = db
        .relationships()
        .read_relationships(leads.org, &leads.selection)
        .await?;
    let stages_to_save = decide_stages(&relationships, &settings.stage_rule, now)?;
    let mut moved_count = 0;
    for stages_batch in stages_to_save.chunks(MAX_LEADS_A_SAVE) {
        let stages = db.stages();
        let statements = vec![
            stages.prepare_record_changes(leads.org, stages_batch, now)?,
            stages.prepare_save_stages(leads.org, stages_batch, now)?,
        ];
        let results = db.batch_results(statements).await?;
        // The first statement writes one change per lead that moved.
        let Some(changes_result) = results.first() else {
            return Err(worker::Error::RustError(
                "D1 answered no result for a stage's changes".into(),
            ));
        };
        moved_count += changes(changes_result)?;
    }
    Ok(moved_count)
}

/// Refreshes, at `now`, the stages of `org`'s leads that are older than what they are decided
/// from (models/stages/stage.rs, `find_stale_lead_ids`), and answers how many moved: after a
/// write that may have changed how leads and their owners stand, and in the cron's sweep.
pub async fn refresh_stale_stages(db: &Db, org: &OrgId, now: i64) -> worker::Result<usize> {
    let stale_lead_ids = db.stages().find_stale_lead_ids(org).await?;
    if stale_lead_ids.is_empty() {
        return Ok(0);
    }
    let stale_leads = LeadsToRefresh {
        org,
        selection: LeadSelection::Picked(&stale_lead_ids),
    };
    refresh_stages(db, &stale_leads, now).await
}

/// Decides, at `now`, the stage of every lead of `org` never decided, with the stale ones, before
/// a list of its leads is answered, so a stage filter never leaves out a lead only for having
/// none yet; nothing when every lead has one, after one quick query. Answers how many moved.
///
/// For example, an org of 277 leads, 274 never decided (the cron never ran, as on a local
/// `wrangler dev`): the first list read decides the 274; the next reads find none undecided.
pub async fn decide_undecided_stages(db: &Db, org: &OrgId, now: i64) -> worker::Result<usize> {
    if !db.stages().has_undecided_leads(org).await? {
        return Ok(0);
    }
    refresh_stale_stages(db, org, now).await
}

/// How long a lead's stage may go undecided at most, in milliseconds: a day. What time alone
/// moves (a window running out, an invitation turning 30 days old) shows within it.
pub const SWEEP_EVERY_MS: i64 = 24 * 60 * 60 * 1000;

/// Sweeps `org`'s stages at `now`, as the cron does every 10 minutes, and answers how many moved:
/// every lead's once its oldest stage was decided [`SWEEP_EVERY_MS`] ago or more, else only the
/// stale ones'.
///
/// For example, with the oldest decided yesterday at 09:00, the sweep at 09:05 today refreshes
/// every lead; the one at 09:15, only those changed since.
pub async fn sweep_org_stages(db: &Db, org: &OrgId, now: i64) -> worker::Result<usize> {
    let oldest_decided_at = db.stages().read_oldest_decided_at(org).await?;
    if !is_full_sweep_due(oldest_decided_at, now) {
        return refresh_stale_stages(db, org, now).await;
    }
    let every_lead = LeadsToRefresh {
        org,
        selection: LeadSelection::All,
    };
    refresh_stages(db, &every_lead, now).await
}

/// Whether every lead's stage is due to be decided again at `now`: when the oldest was decided
/// [`SWEEP_EVERY_MS`] ago or more (0 for a lead never decided); never for an org with no lead.
///
/// | oldest decided            | due |
/// | ------------------------- | --- |
/// | a day ago, to the ms      | yes |
/// | a day less a minute ago   | no  |
/// | never (0)                 | yes |
/// | no lead (`None`)          | no  |
fn is_full_sweep_due(oldest_decided_at: Option<i64>, now: i64) -> bool {
    oldest_decided_at.is_some_and(|decided_at| now - decided_at >= SWEEP_EVERY_MS)
}

/// Decides each lead's stage by `rule` at `now`, as it is saved: its reason in JSON, and a new
/// id for its change, should it have moved.
fn decide_stages(
    relationships: &[LeadRelationship],
    rule: &StageRule,
    now: i64,
) -> worker::Result<Vec<StageToSave>> {
    relationships
        .iter()
        .map(|lead_relationship| {
            let staged = decide_stage(&lead_relationship.relationship, rule, now);
            Ok(StageToSave {
                lead_id: lead_relationship.lead_id.clone(),
                change_id: random::id()
                    .map_err(|error| worker::Error::RustError(error.to_string()))?,
                stage: staged.stage,
                reason: serde_json::to_string(&staged.reason)
                    .map_err(|error| worker::Error::RustError(error.to_string()))?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::ids::LeadId;
    use xsocial_core::stages::relationship::Relationship;
    use xsocial_core::stages::stage::Stage;

    // Nov 26, 2026 at 00:00 UTC, in milliseconds.
    const NOW: i64 = 1_795_651_200_000;

    #[test]
    fn sweeps_every_lead_once_the_oldest_stage_is_a_day_old() {
        assert!(is_full_sweep_due(Some(NOW - SWEEP_EVERY_MS), NOW));
        assert!(!is_full_sweep_due(Some(NOW - SWEEP_EVERY_MS + 60_000), NOW));
        assert!(is_full_sweep_due(Some(0), NOW), "a lead never decided");
        assert!(!is_full_sweep_due(None, NOW), "an org with no lead");
    }

    #[test]
    fn decides_each_lead_s_stage_with_its_reason_in_json_and_a_change_id() {
        let archived_lead = LeadRelationship {
            lead_id: LeadId::parse("sara").unwrap(),
            relationship: Relationship {
                archived: true,
                ..Relationship::default()
            },
        };

        let stages_to_save = decide_stages(&[archived_lead], &StageRule::DEFAULT, 1).unwrap();

        let [stage_to_save] = stages_to_save.as_slice() else {
            panic!("one lead, one stage: {stages_to_save:?}");
        };
        assert_eq!(stage_to_save.lead_id.as_str(), "sara");
        assert_eq!(stage_to_save.stage, Stage::Abandoned);
        assert_eq!(stage_to_save.reason, r#"{"rule":"archived"}"#);
        assert_eq!(stage_to_save.change_id.len(), 36, "a UUID");
    }
}
