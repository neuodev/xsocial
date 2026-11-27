//! The actions on each lead's stage in the cycle from the first comment to a customer
//! (docs/warm.md): reading it, recording how leads stand to the user's LinkedIn account, the
//! user's marks on a lead, the user's warm leads to connect with, and the org's stage settings
//! read, previewed and saved.
//!
//! Each lives once, here, on `AppState`. The window's commands (commands/stages.rs) and the MCP
//! tools (mcp/stages.rs) are thin wrappers over them, as remote/stages.rs holds their routes.
//! Xsocial only recommends: it never connects with a lead nor messages one; the user does, and
//! says so here. Each change forgets the leads read for searching and tells the window at once,
//! as the API also tells every desktop of the org once a stage moved.

use futures_util::future::try_join_all;
use serde_json::json;
use xsocial_core::ids::LeadId;
use xsocial_core::stages::mark::Mark;
use xsocial_core::stages::rule::StageRule;
use xsocial_core::stages::stage::Stage;

use super::{AppState, Error};
use crate::remote::stages::{ConnectionReading, LeadStage, StagePreview};
use crate::search;

/// The most leads one call marks, or takes a mark back from: a page of the Leads screen, or of
/// list_leads.
pub const MAX_MARKED_LEADS: usize = 100;

// Refuses a call naming no lead, or more than MAX_MARKED_LEADS.
fn check_marked_count(leads: &[LeadId]) -> Result<(), Error> {
    if leads.is_empty() || leads.len() > MAX_MARKED_LEADS {
        return Err(Error(format!("name 1 to {MAX_MARKED_LEADS} leads at once")));
    }
    Ok(())
}

impl AppState {
    /// Reads lead `lead`'s stage: why, in one line, since when, each member's connection with
    /// it, the marks on it and its moves between stages. Refused for no such lead.
    pub async fn read_lead_stage(&self, lead: &LeadId) -> Result<LeadStage, Error> {
        self.account
            .remote()?
            .read_lead_stage(lead)
            .await?
            .ok_or_else(|| Error("no such lead".to_string()))
    }

    /// Records `readings` of how leads stand to the user's LinkedIn account, and returns how
    /// many were of the org's leads; a profile that is no lead counts for nothing. The leads are
    /// read again only when one was.
    pub async fn record_connections(&self, readings: &[ConnectionReading]) -> Result<usize, Error> {
        let recorded_count = self.account.remote()?.record_connections(readings).await?;
        if recorded_count > 0 {
            self.changed_leads();
        }
        Ok(recorded_count)
    }

    /// Marks each of `leads` with `mark`, at most [`MAX_MARKED_LEADS`] at once: the user sent
    /// them the first message, or they became customers. All are asked at once; the first that
    /// fails (a lead removed meanwhile) is the answer, the others marked all the same.
    pub async fn set_lead_marks(&self, leads: &[LeadId], mark: Mark) -> Result<(), Error> {
        check_marked_count(leads)?;
        let remote = self.account.remote()?;
        let marked = try_join_all(leads.iter().map(|lead| remote.set_lead_mark(lead, mark))).await;
        self.changed_leads();
        marked.map(|_| ())
    }

    /// Takes `mark` back from each of `leads`, whoever set it, at most [`MAX_MARKED_LEADS`] at
    /// once, as [`AppState::set_lead_marks`] sets them.
    pub async fn clear_lead_marks(&self, leads: &[LeadId], mark: Mark) -> Result<(), Error> {
        check_marked_count(leads)?;
        let remote = self.account.remote()?;
        let cleared =
            try_join_all(leads.iter().map(|lead| remote.clear_lead_mark(lead, mark))).await;
        self.changed_leads();
        cleared.map(|_| ())
    }

    /// Lists the signed-in member's own warm leads, those to connect with now (docs/warm.md, §8),
    /// in the order a run checks them, a page from the lead `cursor` on (the first with `None`),
    /// with how many there are in all: the panel's To connect. A warm lead is never connected:
    /// once connected, it moves on to `connected`.
    pub async fn list_leads_to_connect(
        &self,
        cursor: Option<String>,
    ) -> Result<search::Page, Error> {
        let member = self.account.me().await?;
        let warm_leads_query = search::Query {
            stages: vec![Stage::Warm],
            owners: vec![member.id],
            order: Some(search::Order::Run),
            cursor,
            ..search::Query::default()
        };
        self.list_leads(&warm_leads_query).await
    }

    /// Reads the org's stage settings: the six numbers its leads are given their stage by.
    pub async fn read_stage_rule(&self) -> Result<StageRule, Error> {
        Ok(self.account.remote()?.org_settings().await?.stage_rule)
    }

    /// Counts the org's leads in each stage by its saved stage settings and by `stage_rule`,
    /// changing nothing: what an admin sees before saving.
    pub async fn preview_stage_rule(&self, stage_rule: &StageRule) -> Result<StagePreview, Error> {
        self.account.remote()?.preview_stage_rule(stage_rule).await
    }

    /// Saves `stage_rule` as the org's stage settings (admins only), which decides every lead's
    /// stage again; refused, saying why, for a number out of its limits.
    pub async fn set_stage_rule(&self, stage_rule: &StageRule) -> Result<(), Error> {
        self.change_org_settings(json!({ "stageRule": stage_rule }))
            .await?;
        self.changed_leads();
        Ok(())
    }
}
