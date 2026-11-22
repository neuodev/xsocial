//! The actions on the LinkedIn pages the member's account viewed (docs/visits.md): recording
//! them, counting them against the limits of their LinkedIn plan, and setting the limits and
//! the plan.
//!
//! Each lives once, here, on `AppState`. The window's commands (commands/visits.rs) and the MCP
//! tools (mcp/visits.rs) are thin wrappers over them, as remote/visits.rs holds their routes.
//! Each change tells the window at once (`notify`), as the API also tells every desktop of the
//! org once it lands.

use xsocial_core::ids::VisitId;
use xsocial_core::visits::{
    LinkedinPlan, MemberVisits, VisitLimits, VisitOrigin, VisitSource, check_visit_limits,
};

use super::{AppState, Error, Topic};
use crate::db;
use crate::remote::visits::{PlanLimitsList, SentVisit};

impl AppState {
    /// Records that the window or its agent (`origin`) just opened `url` in the default
    /// browser, as Xsocial's visit. The extension records the same load as the member's own,
    /// and the API keeps this one in its place (docs/visits.md, §2). A page off LinkedIn
    /// records nothing: the API leaves it out.
    ///
    ///     record_open("https://www.linkedin.com/in/sara-ali", VisitOrigin::Window)
    ///       → { id: "6f1c…", url: "…/in/sara-ali", source: "xsocial", origin: "window", visitedAt: now }
    pub async fn record_open(&self, url: &str, origin: VisitOrigin) -> Result<(), Error> {
        let id = VisitId::parse(&db::new_id())
            .ok_or_else(|| Error("could not make the visit's id".to_string()))?;
        let opened_visit = SentVisit {
            id,
            url: url.to_string(),
            source: VisitSource::Xsocial,
            origin: Some(origin),
            visited_at: db::now(),
        };
        self.record_visits(&[opened_visit]).await?;
        Ok(())
    }

    /// Records the visits the Chrome extension sends, and returns how many were new. The
    /// window's counts are reloaded only when one was.
    pub async fn record_visits(&self, visits: &[SentVisit]) -> Result<usize, Error> {
        let recorded = self.account.remote()?.record_visits(visits).await?;
        if recorded > 0 {
            (self.notify)(&[Topic::Visits]);
        }
        Ok(recorded)
    }

    /// Counts the member's own visits: the profiles they viewed in the last day, week and month,
    /// from each source, against the limits of their plan, and their last 30 days.
    pub async fn count_visits(&self) -> Result<MemberVisits, Error> {
        self.account.remote()?.read_my_visits().await
    }

    /// Counts another member's visits, for an admin: counts only, never the pages they viewed.
    pub async fn count_member_visits(&self, user: &str) -> Result<MemberVisits, Error> {
        self.account.remote()?.read_member_visits(user).await
    }

    /// Lists every LinkedIn plan's limits: the org's for each plan it set, the starting ones for
    /// the rest.
    pub async fn list_visit_limits(&self) -> Result<PlanLimitsList, Error> {
        self.account.remote()?.read_visit_limits().await
    }

    /// Sets `plan`'s three limits (admins only), and returns every plan's. A limit of 0 is
    /// refused here, with why, before the API is asked.
    pub async fn set_visit_limits(
        &self,
        plan: LinkedinPlan,
        limits: &VisitLimits,
    ) -> Result<PlanLimitsList, Error> {
        if let Some(problem) = check_visit_limits(limits) {
            return Err(Error(problem));
        }
        let plan_limits = self
            .account
            .remote()?
            .set_visit_limits(plan, limits)
            .await?;
        (self.notify)(&[Topic::Visits]);
        Ok(plan_limits)
    }

    /// Sets the member's LinkedIn plan, which sets the limits their visits are weighed
    /// against; `None` forgets it, which weighs them as `free`.
    pub async fn set_linkedin_plan(&self, plan: Option<LinkedinPlan>) -> Result<(), Error> {
        self.change_member_settings(serde_json::json!({ "linkedinPlan": plan }))
            .await?;
        (self.notify)(&[Topic::Visits]);
        Ok(())
    }

    /// Turns counting the member's own LinkedIn browsing on or off. Only the window does this:
    /// Claude never changes it.
    pub async fn set_count_browsing(&self, on: bool) -> Result<(), Error> {
        self.change_member_settings(serde_json::json!({ "countBrowsing": on }))
            .await?;
        (self.notify)(&[Topic::Visits]);
        Ok(())
    }
}
