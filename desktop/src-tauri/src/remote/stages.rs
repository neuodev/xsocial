//! Reaches the API's stage routes (api/src/stages/; docs/warm.md): each lead's stage in the
//! cycle from the first comment to a customer, how it stands to each member's LinkedIn account,
//! the members' marks on it, and the org's stage settings previewed. The stage settings
//! themselves are saved with the org's other settings (remote/settings.rs).
//!
//! The answers are read into the desktop's own shapes here, the stages, reasons and marks being
//! core's, so the window and MCP get the same JSON the API gave.

use reqwest::Method;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::ids::{LeadId, UserId};
use xsocial_core::stages::connection::{ConnectionSource, ConnectionState};
use xsocial_core::stages::mark::Mark;
use xsocial_core::stages::reason::Reason;
use xsocial_core::stages::rule::StageRule;
use xsocial_core::stages::stage::Stage;

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

/// The most readings the API records in one request (api/src/stages/connections.rs,
/// `MAX_READINGS`).
pub const MAX_READINGS_SENT: usize = 100;

/// A lead's stage, as the API answers it (`GET /leads/<id>/stage`): why, in one line, since when,
/// each member's connection with it, the marks on it and its moves between stages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LeadStage {
    pub stage: Stage,
    /// Which part of the rule decided it, with the counts and times it decided by.
    pub reason: Reason,
    /// The reason in one line: "Replied once and reacted once after 2 comments in 30 days".
    pub line: String,
    /// When the lead entered this stage, in milliseconds since 1970.
    pub since: i64,
    /// When the stage was last decided, in milliseconds since 1970.
    pub computed_at: i64,
    /// How the lead stands to each member's LinkedIn account it was read for, the most recently
    /// read first; only its owner's counts for its stage.
    pub connections: Vec<MemberConnection>,
    pub marks: Vec<LeadMark>,
    /// Its moves between stages, the oldest first.
    pub history: Vec<StageChange>,
}

/// A lead's connection with one member's LinkedIn account, as last read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberConnection {
    pub member_id: UserId,
    pub state: ConnectionState,
    pub source: ConnectionSource,
    /// Since when it has been in this state, in milliseconds since 1970.
    pub since: i64,
    /// When it was last read, in milliseconds since 1970.
    pub seen_at: i64,
}

/// A member's mark on a lead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LeadMark {
    pub mark: Mark,
    /// The member who set it.
    pub member_id: UserId,
    /// When, in milliseconds since 1970.
    pub created_at: i64,
}

/// One move of a lead from one stage to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StageChange {
    /// The stage it left; null for its first.
    pub from_stage: Option<Stage>,
    pub to_stage: Stage,
    /// When, in milliseconds since 1970.
    pub changed_at: i64,
}

/// A reading of how a lead stands to the user's LinkedIn account, as the extension read it from
/// the lead's profile, the user set it, or Claude recorded it when the user said so.
///
/// ```json
/// { "leadUrl": "https://www.linkedin.com/in/sara-ali", "state": "invited", "source": "page",
///   "seenAt": 1795348800000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionReading {
    /// The lead's LinkedIn profile, in any form.
    pub lead_url: String,
    /// `connected` (1st degree), `invited` (the user's invitation pending) or `not-connected`.
    pub state: ConnectionState,
    /// `page` (read from the lead's profile), `manual` (the user set it) or `claude` (the user
    /// told Claude).
    pub source: ConnectionSource,
    /// When it was read, in milliseconds since 1970.
    pub seen_at: i64,
}

/// How many of the org's leads one stage holds, by the saved stage settings and by others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StageCount {
    pub stage: Stage,
    pub saved: u32,
    pub proposed: u32,
}

/// What other stage settings would do (`POST /stages/preview`): one count for every stage, in
/// the cycle's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StagePreview {
    pub counts: Vec<StageCount>,
}

/// How many of the member's leads were in one stage when a period began and are in another (or
/// the same) now (`GET /analytics/engagement`'s `stageMoves`): one band of Analytics' stage flow.
/// For example, `{ fromStage: "warming", toStage: "warm", leads: 4 }`; `fromStage` null for
/// leads with no stage yet then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StageMoveCount {
    pub from_stage: Option<Stage>,
    pub to_stage: Stage,
    pub leads: u32,
}

/// How many of the org's leads one stage holds now, and how many of them the runs checked over
/// the coverage's days (`GET /analytics/coverage`'s `stages`): how far the budget reaches each
/// stage. For example, `{ stage: "warm", leads: 40, checked: 31 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StageCoverage {
    pub stage: Stage,
    pub leads: u32,
    pub checked: u32,
}

/// `POST /leads/connections`'s answer: how many readings were of the org's leads.
#[derive(Deserialize)]
struct RecordedReadings {
    recorded: usize,
}

impl Remote {
    /// Reads lead `lead`'s stage, with why, its connections, marks and history; `None` for no
    /// such lead, or one removed. A lead never decided is decided first.
    pub async fn read_lead_stage(&self, lead: &LeadId) -> Result<Option<LeadStage>, Error> {
        self.maybe(&format!("/leads/{}/stage", segment(lead.as_str())))
            .await
    }

    /// Records `readings` of leads' connections with the user's account,
    /// [`MAX_READINGS_SENT`] at a time, and returns how many were of the org's leads.
    pub async fn record_connections(&self, readings: &[ConnectionReading]) -> Result<usize, Error> {
        let mut recorded_count = 0;
        for readings_chunk in readings.chunks(MAX_READINGS_SENT) {
            let recorded: RecordedReadings = self
                .post("/leads/connections", json!({ "readings": readings_chunk }))
                .await?;
            recorded_count += recorded.recorded;
        }
        Ok(recorded_count)
    }

    /// Sets `mark` on lead `lead`, as the user's when not set already.
    pub async fn set_lead_mark(&self, lead: &LeadId, mark: Mark) -> Result<(), Error> {
        self.done(Method::PUT, &mark_path(lead, mark), json!({}))
            .await
    }

    /// Clears `mark` from lead `lead`, whoever set it.
    pub async fn clear_lead_mark(&self, lead: &LeadId, mark: Mark) -> Result<(), Error> {
        self.done(Method::DELETE, &mark_path(lead, mark), json!({}))
            .await
    }

    /// Counts the org's leads in each stage by its saved stage settings and by `stage_rule`,
    /// changing nothing.
    pub async fn preview_stage_rule(&self, stage_rule: &StageRule) -> Result<StagePreview, Error> {
        self.post("/stages/preview", json!({ "stageRule": stage_rule }))
            .await
    }
}

// The path of `mark` on lead `lead`: "/leads/7f3a…/marks/messaged".
fn mark_path(lead: &LeadId, mark: Mark) -> String {
    format!("/leads/{}/marks/{}", segment(lead.as_str()), mark.as_str())
}
