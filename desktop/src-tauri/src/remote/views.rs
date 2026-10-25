//! The views of each member's own LinkedIn profile by the org's leads, on the API
//! (api/src/views.rs). The Chrome extension reads them off LinkedIn's pages and tells the app
//! (mcp.rs), which tells the API.

use serde::Deserialize;
use serde_json::json;

use crate::remote::{Remote, query};
use crate::state::{Error, LeadViews, Viewer};

/// The most viewers one request takes (api/src/views.rs).
pub const MAX_ASKED: usize = 100;

#[derive(Deserialize)]
struct Viewers {
    leads: Vec<LeadViews>,
}

impl Remote {
    /// Records the views of the member's profile a page shows, by the leads among the viewers;
    /// the leads whose views changed, with all their views, [`MAX_ASKED`] viewers a request.
    pub async fn record_views(&self, viewers: &[Viewer]) -> Result<Vec<LeadViews>, Error> {
        let mut changed: Vec<LeadViews> = Vec::new();
        for chunk in viewers.chunks(MAX_ASKED) {
            let answer: Viewers = self
                .post("/profile-views", json!({ "viewers": chunk }))
                .await?;
            for lead in answer.leads {
                changed.retain(|known| known.lead.id != lead.lead.id);
                changed.push(lead);
            }
        }
        Ok(changed)
    }

    /// The leads among `profiles`, in their order, once each, with their views of the member's
    /// profile.
    pub async fn viewers(&self, profiles: &[String]) -> Result<Vec<LeadViews>, Error> {
        let mut found: Vec<LeadViews> = Vec::new();
        for chunk in profiles.chunks(MAX_ASKED) {
            let answer: Viewers = self
                .post("/profile-views/viewers", json!({ "profiles": chunk }))
                .await?;
            for lead in answer.leads {
                if !found.iter().any(|known| known.lead.id == lead.lead.id) {
                    found.push(lead);
                }
            }
        }
        Ok(found)
    }

    /// The leads who viewed the member's profile since `since`, the latest viewer first.
    pub async fn views(&self, since: i64) -> Result<Vec<LeadViews>, Error> {
        let path = query(
            "/profile-views",
            &[("since", Some(since.max(0).to_string()))],
        );
        let answer: Viewers = self.get(&path).await?;
        Ok(answer.leads)
    }
}
