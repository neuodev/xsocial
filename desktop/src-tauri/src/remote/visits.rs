//! Reaches the API's visit routes (api/src/visits.rs; docs/visits.md): the LinkedIn pages the
//! member's account viewed, and the limits the org set for each LinkedIn plan.
//!
//! The Chrome extension records each LinkedIn page that loads, and sends the visits through
//! the app (mcp/visits.rs), which sends them on here; the window records the pages it opens in
//! the browser the same way (state/visits.rs, `record_open`). The window and Claude read the counts
//! back the same way, as core's [`MemberVisits`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::ids::VisitId;
use xsocial_core::visits::{
    LinkedinPlan, MemberVisits, PlanLimitsSummary, VisitLimits, VisitOrigin, VisitSource,
};

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

/// The most visits the API records in one request (api/src/visits.rs, `MAX_VISITS`).
pub const MAX_VISITS_SENT: usize = 100;

/// A visit as the extension records it, passed on to the API as it is; or one the window
/// opened, as `record_open` makes it.
///
/// ```json
/// { "id": "6f1c3a2e-…", "url": "https://www.linkedin.com/in/sara-ali/", "source": "xsocial",
///   "origin": "window", "visitedAt": 1795348800000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SentVisit {
    /// The UUID made for it, so sending it twice records it once.
    pub id: VisitId,
    /// The page's address, as Chrome loaded it.
    pub url: String,
    /// `xsocial` for a page the extension or the window opened for Xsocial, `own` for the
    /// member's browsing.
    pub source: VisitSource,
    /// Where in Xsocial the page was opened from: `panel`, `window` or `agent`; null for the
    /// member's own visits.
    #[serde(default)]
    pub origin: Option<VisitOrigin>,
    /// When Chrome loaded the page, or the window opened it, in milliseconds since 1970.
    pub visited_at: i64,
}

/// Every LinkedIn plan's limits, as the API answers them, in the order the settings list them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanLimitsList {
    pub plans: Vec<PlanLimitsSummary>,
}

/// `POST /visits`'s answer: how many of the visits were new.
#[derive(Deserialize)]
struct Recorded {
    recorded: usize,
}

impl Remote {
    /// Records `visits` for the member, [`MAX_VISITS_SENT`] at a time, and returns how many
    /// were new. A visit sent before isn't counted again.
    pub async fn record_visits(&self, visits: &[SentVisit]) -> Result<usize, Error> {
        let mut recorded_count = 0;
        for visits_chunk in visits.chunks(MAX_VISITS_SENT) {
            let recorded: Recorded = self
                .post("/visits", json!({ "visits": visits_chunk }))
                .await?;
            recorded_count += recorded.recorded;
        }
        Ok(recorded_count)
    }

    /// Reads the member's own visits: their counts, limits, levels and last 30 days.
    pub async fn read_my_visits(&self) -> Result<MemberVisits, Error> {
        self.get("/me/visits").await
    }

    /// Reads another member's visits, for an admin: counts only, never the pages they viewed.
    pub async fn read_member_visits(&self, user: &str) -> Result<MemberVisits, Error> {
        self.get(&format!("/members/{}/visits", segment(user)))
            .await
    }

    /// Reads every LinkedIn plan's limits.
    pub async fn read_visit_limits(&self) -> Result<PlanLimitsList, Error> {
        self.get("/visit-limits").await
    }

    /// Sets `plan`'s three limits (admins only), and returns every plan's.
    pub async fn set_visit_limits(
        &self,
        plan: LinkedinPlan,
        limits: &VisitLimits,
    ) -> Result<PlanLimitsList, Error> {
        let limits_body = serde_json::to_value(limits)
            .map_err(|error| Error(format!("the limits can't be sent: {error}")))?;
        self.put(&format!("/visit-limits/{}", plan.as_str()), limits_body)
            .await
    }
}
