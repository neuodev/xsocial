//! The routes on the org's stage settings as a whole (docs/warm.md, §8 and §9): previewing what
//! other settings would do before an admin saves them, and refreshing every lead's stage. Saving
//! the settings themselves is `PUT …/settings` (settings.rs, `stageRule`). Each route enters the
//! org first (orgs.rs, `enter`).
//!
//! ```json
//! POST /v1/orgs/<org>/stages/preview   { "stageRule": { "warm": { "windowDays": 60, … }, … } }
//! 200 { "counts": [{ "stage": "new", "saved": 1345, "proposed": 1345 },
//!                  { "stage": "warm", "saved": 25, "proposed": 41 }, …] }
//! POST /v1/orgs/<org>/stages/refresh   (admins)
//! 200 { "moved": 3 }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::stages::rule::{StageRule, check_stage_rule};
use xsocial_core::stages::stage::Stage;
use xsocial_core::stages::staged::decide_stage;

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::ids::parse_org_id;
use crate::models::stages::relationship::{LeadRelationship, LeadSelection};
use crate::orgs;
use crate::settings::admin;
use crate::stages::refresh::{LeadsToRefresh, refresh_stages};

/// `POST /v1/orgs/<org>/stages/preview`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PreviewAsked {
    stage_rule: StageRule,
}

/// How many of the org's leads one stage holds, by the saved settings and by the proposed ones.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct StageCount {
    stage: Stage,
    saved: usize,
    proposed: usize,
}

/// What the preview answers: one count for each stage, in the cycle's order.
#[derive(Serialize)]
struct Preview {
    counts: Vec<StageCount>,
}

/// What a refresh answers: how many leads moved to another stage.
#[derive(Serialize)]
struct Refreshed {
    moved: usize,
}

/// The rules a preview compares: the org's saved stage settings and the proposed ones.
struct ComparedRules<'a> {
    saved: &'a StageRule,
    proposed: &'a StageRule,
}

/// `POST /v1/orgs/<org>/stages/preview`: counts the org's leads in each stage by its saved stage
/// settings and by `stageRule`, both decided now, changing nothing; a 400 for settings out of
/// their limits. Any member may preview; only an admin saves.
pub async fn preview_stage_rule(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let preview_asked: PreviewAsked = http::body(request).await?;
    if let Some(problem) = check_stage_rule(&preview_asked.stage_rule) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let org_id = parse_org_id(org)?;
    let org_settings = call.db.settings().read_org(&org_id).await?;
    let relationships = call
        .db
        .relationships()
        .read_relationships(&org_id, &LeadSelection::All)
        .await?;
    let compared_rules = ComparedRules {
        saved: &org_settings.stage_rule,
        proposed: &preview_asked.stage_rule,
    };
    let counts = count_stages(&relationships, &compared_rules, call.now);
    // A preview writes nothing, so no desktop is told of it.
    http::unchanged_if(true, http::json(200, &Preview { counts })?)
}

/// `POST /v1/orgs/<org>/stages/refresh`: decides every lead's stage again now, and answers how
/// many moved. Only an admin may: the daily sweep does it for everyone anyway.
pub async fn refresh_org_stages(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let org_id = parse_org_id(org)?;
    let every_lead = LeadsToRefresh {
        org: &org_id,
        selection: LeadSelection::All,
    };
    let moved = refresh_stages(call.db, &every_lead, call.now).await?;
    http::unchanged_if(moved == 0, http::json(200, &Refreshed { moved })?)
}

/// Counts the leads of `relationships` in each stage by both of `compared_rules` at `now`, one
/// count for every stage in the cycle's order, a stage none holds counted 0.
///
/// For example, a lead who replied and reacted 40 days ago is warming by a 30-day window and warm
/// by a 60-day one: `{ stage: warming, saved: 1, proposed: 0 }`, `{ stage: warm, saved: 0,
/// proposed: 1 }`.
fn count_stages(
    relationships: &[LeadRelationship],
    compared_rules: &ComparedRules,
    now: i64,
) -> Vec<StageCount> {
    let decide_stages = |rule: &StageRule| -> Vec<Stage> {
        relationships
            .iter()
            .map(|lead_relationship| decide_stage(&lead_relationship.relationship, rule, now).stage)
            .collect()
    };
    let saved_stages = decide_stages(compared_rules.saved);
    let proposed_stages = decide_stages(compared_rules.proposed);
    Stage::ALL
        .into_iter()
        .map(|stage| StageCount {
            stage,
            saved: saved_stages.iter().filter(|saved| **saved == stage).count(),
            proposed: proposed_stages
                .iter()
                .filter(|proposed| **proposed == stage)
                .count(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::engagements::Part;
    use xsocial_core::ids::LeadId;
    use xsocial_core::stages::relationship::{Engagement, Relationship, Signal, SignalKind};
    use xsocial_core::stages::rule::WarmRule;

    const DAY_MS: i64 = 24 * 60 * 60 * 1000;

    // Nov 26, 2026 at 00:00 UTC, in milliseconds.
    const NOW: i64 = 1_795_651_200_000;

    #[test]
    fn counts_each_stage_by_the_saved_and_the_proposed_settings() {
        let warm_40_days_ago = LeadRelationship {
            lead_id: LeadId::parse("sara").unwrap(),
            relationship: Relationship {
                signals: vec![
                    Signal {
                        kind: SignalKind::Reply,
                        at: NOW - 40 * DAY_MS,
                    },
                    Signal {
                        kind: SignalKind::Reaction,
                        at: NOW - 41 * DAY_MS,
                    },
                ],
                engagements: vec![Engagement {
                    part: Part::Comment,
                    at: NOW - 42 * DAY_MS,
                }],
                ..Relationship::default()
            },
        };
        let untouched = LeadRelationship {
            lead_id: LeadId::parse("omar").unwrap(),
            relationship: Relationship::default(),
        };
        let window_of_60_days = StageRule {
            warm: WarmRule {
                window_days: 60,
                ..StageRule::DEFAULT.warm
            },
            ..StageRule::DEFAULT
        };
        let compared_rules = ComparedRules {
            saved: &StageRule::DEFAULT,
            proposed: &window_of_60_days,
        };

        let counts = count_stages(&[warm_40_days_ago, untouched], &compared_rules, NOW);

        assert_eq!(counts.len(), Stage::ALL.len(), "every stage, even empty");
        let count_of = |stage: Stage| counts.iter().find(|count| count.stage == stage);
        assert_eq!(
            count_of(Stage::Warming),
            Some(&StageCount {
                stage: Stage::Warming,
                saved: 1,
                proposed: 0
            })
        );
        assert_eq!(
            count_of(Stage::Warm),
            Some(&StageCount {
                stage: Stage::Warm,
                saved: 0,
                proposed: 1
            })
        );
        assert_eq!(
            count_of(Stage::New),
            Some(&StageCount {
                stage: Stage::New,
                saved: 1,
                proposed: 1
            })
        );
    }
}
