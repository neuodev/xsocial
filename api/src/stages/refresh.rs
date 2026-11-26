//! Decides and saves the stage of an org's leads: reads how each lead and its owner stand
//! (models/stages/relationship.rs), decides its stage by the org's stage settings with core's
//! `decide_stage`, and saves it, writing a change for each lead whose stage moved
//! (models/stages/stage.rs).
//!
//! It runs after each write that can move a lead's stage, for the leads written (a connection,
//! a mark), and for every lead in the daily sweep, which also catches what time alone moves: a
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
