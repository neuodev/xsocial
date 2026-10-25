//! The org's publications on the API (api/src/publications.rs): its posts in Publora, with what
//! the API keeps of each (its idea, refs, tags, which library file each medium is). The answers
//! are packages/core's (`publications`), as the API writes them, the shapes the window's
//! commands and the MCP tools answer too.

use reqwest::Method;
use serde_json::{json, to_value};
use xsocial_core::insights::answer::Insights;
use xsocial_core::metrics::PublicationMetrics;
use xsocial_core::publications::{
    NewPublication, Publication, PublicationChange, PublicationPage, Span, Status,
};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

impl Remote {
    /// A page of the org's publications, the latest made first (the scheduled, soonest first),
    /// of `status` when given, timed within `span` when given (milliseconds, both ends in: a
    /// calendar's weeks), from the page `from` names (the previous page's `next`).
    pub async fn publications(
        &self,
        status: Option<Status>,
        span: Option<Span>,
        from: Option<&str>,
    ) -> Result<PublicationPage, Error> {
        self.get(&query(
            "/publications",
            &[
                ("status", status.map(|status| status.as_str().to_string())),
                ("after", span.map(|span| span.after.to_string())),
                ("before", span.map(|span| span.before.to_string())),
                ("from", from.map(str::to_string)),
            ],
        ))
        .await
    }

    /// The org's publication `id`, whole; `None` when Publora has none of that id.
    pub async fn publication(&self, id: &str) -> Result<Option<Publication>, Error> {
        self.maybe(&format!("/publications/{}", segment(id))).await
    }

    /// Drafts `draft` in the org's Publora; the publication, whole.
    pub async fn draft_publication(&self, draft: &NewPublication) -> Result<Publication, Error> {
        let body = to_value(draft).map_err(|error| Error(format!("a draft: {error}")))?;
        self.post("/publications", body).await
    }

    /// Changes what `change` gives of the publication `id`; `None` when Publora has none of that
    /// id.
    pub async fn update_publication(
        &self,
        id: &str,
        change: &PublicationChange,
    ) -> Result<Option<Publication>, Error> {
        let body =
            to_value(change).map_err(|error| Error(format!("a publication's change: {error}")))?;
        self.put_or_missing(&format!("/publications/{}", segment(id)), body)
            .await
    }

    /// Deletes the publication `id`; false when there was none.
    pub async fn delete_publication(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/publications/{}", segment(id)))
            .await
    }

    /// Puts the library's file `asset_id` into the publication `id`; the publication, whole.
    pub async fn add_publication_medium(
        &self,
        id: &str,
        asset_id: &str,
    ) -> Result<Publication, Error> {
        let path = format!("/publications/{}/media", segment(id));
        self.post(&path, json!({ "assetId": asset_id })).await
    }

    /// Schedules the publication `id` at `at` (milliseconds since 1970), or reschedules it; the
    /// publication, whole. Refused, with why, for a time past or too soon, or a post breaking a
    /// limit on one of its platforms.
    pub async fn schedule_publication(&self, id: &str, at: i64) -> Result<Publication, Error> {
        let path = format!("/publications/{}/schedule", segment(id));
        self.post(&path, json!({ "at": at })).await
    }

    /// Sends the publication `id` now; the publication, whole, as Publora has it then.
    pub async fn publish_now(&self, id: &str) -> Result<Publication, Error> {
        let path = format!("/publications/{}/publish", segment(id));
        self.post(&path, json!({})).await
    }

    /// Takes the scheduled publication `id` back to a draft; the publication, whole.
    pub async fn unschedule_publication(&self, id: &str) -> Result<Publication, Error> {
        let path = format!("/publications/{}/unschedule", segment(id));
        self.post(&path, json!({})).await
    }

    /// What the org's posts that went out within `span` say (api/src/insights.rs): by week, best
    /// time, what works and the best of them, in the user's time zone, read from Publora now.
    /// Refused (400) for a span over 92 days.
    pub async fn insights(&self, span: Span) -> Result<Insights, Error> {
        self.get(&query(
            "/insights",
            &[
                ("after", Some(span.after.to_string())),
                ("before", Some(span.before.to_string())),
            ],
        ))
        .await
    }

    /// How the publication `id` did on each of its channels, each post linked, read from Publora
    /// now (api/src/metrics.rs); `None` when Publora has none of that id.
    pub async fn publication_metrics(&self, id: &str) -> Result<Option<PublicationMetrics>, Error> {
        self.maybe(&format!("/publications/{}/metrics", segment(id)))
            .await
    }

    /// Takes the medium `media_id` off the publication `id`; the publication, whole.
    pub async fn remove_publication_medium(
        &self,
        id: &str,
        media_id: &str,
    ) -> Result<Publication, Error> {
        let path = format!("/publications/{}/media/{}", segment(id), segment(media_id));
        self.json(Method::DELETE, &path, None).await
    }
}
