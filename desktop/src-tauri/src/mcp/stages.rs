//! The MCP tools on each lead's stage in the cycle from the first comment to a customer
//! (docs/warm.md): one tool per `AppState` action (state/stages.rs), as the window's commands
//! are (commands/stages.rs), so Claude sees where each lead stands as the window does. The
//! Chrome extension records the connections it reads from the profiles the user opens through
//! `record_connections`. Claude recommends (engage, connect now, send the first message) and
//! never connects or sends: the user does. A table of tools of its own, `stages_router()`, which
//! mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::ids::LeadId;
use xsocial_core::stages::mark::Mark;
use xsocial_core::stages::rule::StageRule;

use super::{Done, Server, done, message};
use crate::remote::stages::{ConnectionReading, LeadStage, StagePreview};
use crate::search;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadStageArgs {
    /// The lead's id, from list_leads.
    pub lead_id: LeadId,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadingsArgs {
    /// The readings to record, at most 500 at once.
    pub readings: Vec<ConnectionReading>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadMarksArgs {
    /// The leads' ids, from list_leads: 1 to 100 at once.
    pub lead_ids: Vec<LeadId>,
    /// `messaged` (the user sent the leads the first message) or `converted` (the leads became
    /// customers).
    pub mark: Mark,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadsToConnectArgs {
    /// Where the page starts: the `next` of the page before; the first page when left out.
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageRuleArgs {
    /// All six stage settings at once, as get_stage_rule returns them.
    pub stage_rule: StageRule,
}

/// How many readings were of the org's leads, as record_connections returns it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RecordedReadings {
    pub recorded: usize,
}

/// The most readings record_connections takes at once: the extension's queue holds at most 500.
const MAX_RECORDED_READINGS: usize = 500;

#[tool_router(router = stages_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "One lead's stage (by its id from list_leads) in the cycle from the first comment to a customer: `new` (the user never engaged), `warming` (engaged, not warm yet), `warm` (replied and came back, or noticed sustained effort, within the org's window: recommend connecting now, if not connected), `invited` (the user's invitation pending), `connected` (1st degree: recommend the first message), `messaged`, `converted`, `cold` (effort with no answer, or an invitation left pending; it warms again on its own), `abandoned` (archived). With `reason` (the part of the rule that decided, with the counts: the lead's `replies`, `reactions`, `views` and the owner's `comments` and `reactions` in the window) and `line`, the reason in one sentence; `since` it entered the stage; `connections`, each member's as last read (only the owner's counts); `marks`; and `history`, its moves between stages. Recommend only: never connect with the lead nor message them yourself."
    )]
    async fn get_lead_stage(
        &self,
        Parameters(args): Parameters<LeadStageArgs>,
    ) -> Result<Json<LeadStage>, String> {
        self.state
            .read_lead_stage(&args.lead_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Records how leads stand to the user's LinkedIn account: each reading's `leadUrl` (the lead's profile, in any form), `state` (`connected`: 1st degree; `invited`: the user's invitation pending; `not-connected`), `source` (`page` for the Chrome extension reading the profile; `claude` when the user told you, as in \"I connected with Sara\"; `manual` for the window) and `seenAt` in milliseconds. The newest reading wins, even over a connection stored before. A profile that is no lead counts for nothing. Returns how many were of leads. Only what the page shows or the user says: never connect with a lead yourself."
    )]
    async fn record_connections(
        &self,
        Parameters(args): Parameters<ReadingsArgs>,
    ) -> Result<Json<RecordedReadings>, String> {
        if args.readings.len() > MAX_RECORDED_READINGS {
            return Err(format!(
                "send at most {MAX_RECORDED_READINGS} readings at once"
            ));
        }
        let recorded = self
            .state
            .record_connections(&args.readings)
            .await
            .map_err(message)?;
        Ok(Json(RecordedReadings { recorded }))
    }

    #[tool(
        description = "Marks leads (1 to 100 at once, by their ids from list_leads; pick them with its `stages` filter, `[\"connected\"]` for instance) with what only the user can say: `messaged`, they sent the leads the first message (counted once connected), or `converted`, the leads became customers. Only when the user says so: never message a lead yourself."
    )]
    async fn set_lead_marks(
        &self,
        Parameters(args): Parameters<LeadMarksArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_lead_marks(&args.lead_ids, args.mark)
            .await
            .map_err(message)?;
        Ok(done("Marked."))
    }

    #[tool(
        description = "Takes a mark back from leads (1 to 100 at once, by their ids from list_leads): `messaged` or `converted`, whoever set it. Only when the user says it was set by mistake."
    )]
    async fn clear_lead_marks(
        &self,
        Parameters(args): Parameters<LeadMarksArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .clear_lead_marks(&args.lead_ids, args.mark)
            .await
            .map_err(message)?;
        Ok(done("Taken back."))
    }

    #[tool(
        description = "The user's own warm leads, those to connect with now (warm: they answered the user's engagement lately, and are not connected yet), in the order a run checks them, a page of 50 from `cursor` (the page before's `next`) on, with `total`, how many there are in all. Recommend connecting with them; never connect yourself: the user does, on LinkedIn."
    )]
    async fn list_leads_to_connect(
        &self,
        Parameters(args): Parameters<LeadsToConnectArgs>,
    ) -> Result<Json<search::Page>, String> {
        self.state
            .list_leads_to_connect(args.cursor)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "The org's stage settings, the six numbers its leads are given their stage by: `warm.windowDays` (how far back signals and comments count; 30), `warm.signals` (signals, a reply among them, that make a lead warm; 2), `warm.comments` (the owner's comments that, with one signal, make it warm; 3), `cold.comments` (comments with no signal after them that a lead can go cold after; 5), `cold.silenceDays` (days with no signal before it is cold; 45) and `inviteDays` (days an invitation may stay pending before the lead is cold; 30)."
    )]
    async fn get_stage_rule(&self) -> Result<Json<StageRule>, String> {
        self.state
            .read_stage_rule()
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Counts the org's leads in each stage by its saved stage settings (`saved`) and by `stageRule` (`proposed`), all six given as get_stage_rule returns them, changing nothing: what other settings would do before an admin saves them with set_stage_rule."
    )]
    async fn preview_stage_rule(
        &self,
        Parameters(args): Parameters<StageRuleArgs>,
    ) -> Result<Json<StagePreview>, String> {
        self.state
            .preview_stage_rule(&args.stage_rule)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Saves `stageRule` as the org's stage settings, all six at once as get_stage_rule returns them (days 1 to 365, signals and comments 1 to 20), which decides every lead's stage again. Only an org's admins can, and only when the user asks: preview it first with preview_stage_rule."
    )]
    async fn set_stage_rule(
        &self,
        Parameters(args): Parameters<StageRuleArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_stage_rule(&args.stage_rule)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }
}
