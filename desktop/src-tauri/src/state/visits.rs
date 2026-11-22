//! The actions on the LinkedIn pages the member's account viewed (docs/visits.md): recording
//! them, counting them against their LinkedIn plan's fixed limits, and setting the plan.
//!
//! Each lives once, here, on `AppState`. The window's commands (commands/visits.rs) and the MCP
//! tools (mcp/visits.rs) are thin wrappers over them, as remote/visits.rs holds their routes.
//! Each change tells the window at once (`notify`), as the API also tells every desktop of the
//! org once it lands.

use xsocial_core::ids::VisitId;
use xsocial_core::visits::{LinkedinPlan, MemberVisits, VisitOrigin, VisitSource};

use super::{AppState, Error, Topic};
use crate::db;
use crate::remote::visits::SentVisit;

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

    /// Sets the member's LinkedIn plan, which sets the limits their visits are weighed
    /// against; `None` forgets it, which weighs them as `free`.
    pub async fn set_linkedin_plan(&self, plan: Option<LinkedinPlan>) -> Result<(), Error> {
        self.change_member_settings(serde_json::json!({ "linkedinPlan": plan }))
            .await?;
        (self.notify)(&[Topic::Visits]);
        Ok(())
    }
}
