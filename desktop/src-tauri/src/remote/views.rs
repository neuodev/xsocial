//! The views of each member's own LinkedIn profile by the org's leads, and the posts the org
//! saved as refs, on the API (api/src/views.rs, api/src/refs.rs). The Chrome extension reads
//! both off LinkedIn's pages and tells the app (mcp.rs), which tells the API.

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::refs::{Post, Ref};
use crate::remote::{Remote, query};
use crate::state::{Error, LeadViews, Viewer};

/// The most viewers, or posts, one request takes (api/src/views.rs, api/src/refs.rs).
pub const MAX_ASKED: usize = 100;

#[derive(Deserialize)]
struct Viewers {
    leads: Vec<LeadViews>,
}

#[derive(Deserialize)]
struct Refs {
    refs: Vec<Ref>,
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

    /// Saves `post` as one of the org's refs; one saved already is brought up to date.
    pub async fn save_ref(&self, post: &Post) -> Result<Ref, Error> {
        let body = serde_json::to_value(post)
            .map_err(|error| Error(format!("the post can't be sent ({error})")))?;
        self.post("/refs", body).await
    }

    /// Every ref of the org's, the latest saved first.
    pub async fn refs(&self) -> Result<Vec<Ref>, Error> {
        let answer: Refs = self.get("/refs").await?;
        Ok(answer.refs)
    }

    /// The refs among the posts `urns`, [`MAX_ASKED`] a request, in no order.
    pub async fn refs_among(&self, urns: &[String]) -> Result<Vec<Ref>, Error> {
        let mut found = Vec::new();
        for chunk in urns.chunks(MAX_ASKED) {
            let answer: Refs = self.post("/refs/among", json!({ "urns": chunk })).await?;
            found.extend(answer.refs);
        }
        Ok(found)
    }

    /// Writes `note` on the ref `id`, or takes it off with `None`; `None` for an unknown id.
    pub async fn set_ref_note(&self, id: &str, note: Option<&str>) -> Result<Option<Ref>, Error> {
        let path = format!("/refs/{}/note", segment(id));
        self.put_or_missing(&path, json!({ "note": note })).await
    }

    /// Forgets the ref `id`; false when there was none.
    pub async fn remove_ref(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/refs/{}", segment(id))).await
    }
}
