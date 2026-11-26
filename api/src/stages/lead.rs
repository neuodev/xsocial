//! The route answering a lead's stage (docs/warm.md, §8): the stage, why in one line, since
//! when, each member's connection with it, the members' marks and its moves between stages. Any
//! member of the org reads it; the route enters the org first (orgs.rs, `enter`).
//!
//! ```json
//! GET /v1/orgs/<org>/leads/<lead>/stage
//! 200 { "stage": "warm",
//!       "reason": { "rule": "replied-and-returned", "lead": { … }, "owner": { … }, "since": … },
//!       "line": "Replied once and reacted once after 2 comments in 30 days",
//!       "since": 1793354400000, "computedAt": 1793440800000,
//!       "connections": [{ "memberId": "…", "state": "not-connected", … }],
//!       "marks": [], "history": [{ "fromStage": null, "toStage": "new", "changedAt": … }] }
//! ```
//!
//! A lead whose stage was never decided (added since the last sweep) has it decided and saved
//! first, so every lead answers one.

use serde::Serialize;
use worker::{Request, Response};
use xsocial_core::ids::{LeadId, OrgId};

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{parse_lead_id, parse_org_id};
use crate::models::stages::connection::MemberConnection;
use crate::models::stages::history::StageChange;
use crate::models::stages::mark::LeadMark;
use crate::models::stages::relationship::LeadSelection;
use crate::models::stages::stage::StoredStage;
use crate::orgs;
use crate::stages::refresh::{LeadsToRefresh, refresh_stages};

/// A lead's stage, as the route answers it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeadStage {
    #[serde(flatten)]
    stored: StoredStage,
    /// The reason in one line, at the time of the answer (core's `describe_reason`).
    line: String,
    connections: Vec<MemberConnection>,
    marks: Vec<LeadMark>,
    history: Vec<StageChange>,
}

/// `GET /v1/orgs/<org>/leads/<lead>/stage`: the lead's stage; a 404 for no such lead, or one
/// removed.
pub async fn show_lead_stage(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    call.db
        .leads()
        .get(org, lead)
        .await?
        .filter(|found_lead| found_lead.removed_at.is_none())
        .ok_or_else(Refusal::not_found)?;
    let org_id = parse_org_id(org)?;
    let lead_id = parse_lead_id(lead)?;

    let stored_stage = read_or_decide_lead_stage(call, &org_id, &lead_id).await?;
    let connections = call
        .db
        .connections()
        .list_lead_connections(&org_id, &lead_id)
        .await?;
    let marks = call.db.marks().list_lead_marks(&org_id, &lead_id).await?;
    let history = call
        .db
        .stage_history()
        .list_lead_stage_changes(&org_id, &lead_id)
        .await?;
    let line = stored_stage.reason.describe_reason(call.now);
    let lead_stage = LeadStage {
        stored: stored_stage,
        line,
        connections,
        marks,
        history,
    };
    Ok(http::json(200, &lead_stage)?)
}

/// Reads `org`'s lead `lead`'s stored stage; one never decided is decided and saved first.
async fn read_or_decide_lead_stage(
    call: &Call<'_>,
    org: &OrgId,
    lead: &LeadId,
) -> Result<StoredStage, Refusal> {
    let stages = call.db.stages();
    if let Some(stored_stage) = stages.read_lead_stage(org, lead).await? {
        return Ok(stored_stage);
    }
    let lead_ids = [lead.clone()];
    let leads_to_refresh = LeadsToRefresh {
        org,
        selection: LeadSelection::Picked(&lead_ids),
    };
    refresh_stages(call.db, &leads_to_refresh, call.now).await?;
    stages
        .read_lead_stage(org, lead)
        .await?
        .ok_or_else(|| Refusal::internal("a lead's stage was not saved"))
}
