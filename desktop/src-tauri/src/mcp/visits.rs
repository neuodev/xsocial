//! The MCP tools on the LinkedIn pages the member's account viewed (docs/visits.md): one tool
//! per `AppState` action (state/visits.rs), as the window's commands are (commands/visits.rs),
//! so Claude sees how close the user is to LinkedIn's limits as the window does. The Chrome
//! extension records the visits through `record_visits`. Counting the user's own browsing is
//! turned on and off in the window only, so it has no tool. A table of tools of its own,
//! `visits_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::visits::{LinkedinPlan, MemberVisits, VisitLimits};

use super::{Done, Server, done, message};
use crate::remote::visits::{PlanLimitsList, SentVisit};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VisitsArgs {
    /// The visits to record, at most 500 at once.
    pub visits: Vec<SentVisit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberArgs {
    /// The member's user id, as list_org_members gives it.
    pub member_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VisitLimitsArgs {
    /// The LinkedIn plan whose limits these are.
    pub plan: LinkedinPlan,
    /// The most profiles in the last day, week and month before the user is warned: each a
    /// whole number from 1, or null for no warning in that period.
    pub limits: VisitLimits,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkedinPlanArgs {
    /// The user's LinkedIn subscription; null forgets it, which weighs them as `free`.
    pub plan: Option<LinkedinPlan>,
}

/// How many of the visits sent were new, as record_visits returns it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RecordedVisits {
    pub recorded: usize,
}

/// The most visits record_visits takes at once: the extension's queue holds at most 500.
const MAX_RECORDED_VISITS: usize = 500;

#[tool_router(router = visits_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "Records the LinkedIn pages the user's account viewed, as the Chrome extension saw each load: its address, `source` (`xsocial` for a page the extension opened for Xsocial, with its `origin`, `panel`, `window` or `agent`; `own` for the user's browsing), when it loaded, and an id the extension made, so a visit sent twice is recorded once. The user's own profile, pages off LinkedIn, and their own browsing while they don't count it, are left out. Returns how many were new. For the Chrome extension."
    )]
    async fn record_visits(
        &self,
        Parameters(args): Parameters<VisitsArgs>,
    ) -> Result<Json<RecordedVisits>, String> {
        if args.visits.len() > MAX_RECORDED_VISITS {
            return Err(format!("send at most {MAX_RECORDED_VISITS} visits at once"));
        }
        let recorded = self
            .state
            .record_visits(&args.visits)
            .await
            .map_err(message)?;
        Ok(Json(RecordedVisits { recorded }))
    }

    #[tool(
        description = "How many LinkedIn profiles the user's account viewed in the last day, week and month (`profiles`: from `xsocial`, the pages Xsocial opened, and `own`, their browsing), against the limits of their LinkedIn plan (`plan`, null for none picked, which counts as `free`; `limits`, null in a period for no warning), with each period's `levels` (`calm`, `near` from 80%, `over` from 100%) and the `worst`; `byKind`, every kind of page (profiles, posts, companies, people searches, the feed, messages, other) by source; `days`, the last 30 days' profiles in the user's time zone; and `countBrowsing`, whether their own browsing is counted. LinkedIn warns accounts that view too many profiles: check this before suggesting the user open more."
    )]
    async fn count_visits(&self) -> Result<Json<MemberVisits>, String> {
        self.state.count_visits().await.map(Json).map_err(message)
    }

    #[tool(
        description = "The same counts as count_visits, for another member of the org (by `memberId`, as list_org_members gives it): counts only, never the pages they viewed. Only an org's admins can."
    )]
    async fn count_member_visits(
        &self,
        Parameters(args): Parameters<MemberArgs>,
    ) -> Result<Json<MemberVisits>, String> {
        self.state
            .count_member_visits(&args.member_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Every LinkedIn plan's profile view limits (`free`, `premium`, `sales-navigator`): the `limits` in force for the last day, week and month (null for no warning), `isSet` (whether the org set them, or they are the plan's starting ones), `start` (the starting limits) and `estimatePerDay` (about how many profiles a day the plan tolerates, as published by tools that view profiles: 150, 500 and 1,000)."
    )]
    async fn list_visit_limits(&self) -> Result<Json<PlanLimitsList>, String> {
        self.state
            .list_visit_limits()
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sets one LinkedIn plan's profile view limits for the whole org: the most profiles a member on that plan views in the last day, week and month before Xsocial warns them (each a whole number from 1, or null for no warning). Only an org's admins can. The starting limits are 40% of the plan's daily estimate a day, 5 such days a week, 3.4 such weeks a month: free 60, 300, 1,000; premium 200, 1,000, 3,400; sales-navigator 400, 2,000, 6,800. Raise them only when the user asks, for example by 20% every two weeks without a warning from LinkedIn. Returns every plan's limits."
    )]
    async fn set_visit_limits(
        &self,
        Parameters(args): Parameters<VisitLimitsArgs>,
    ) -> Result<Json<PlanLimitsList>, String> {
        self.state
            .set_visit_limits(args.plan, &args.limits)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sets the user's LinkedIn subscription (`free`, `premium` or `sales-navigator`), which sets the limits their profile views are weighed against; null forgets it, which weighs them as `free`, the safest. Only when the user says which plan they are on."
    )]
    async fn set_linkedin_plan(
        &self,
        Parameters(args): Parameters<LinkedinPlanArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_linkedin_plan(args.plan)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }
}
