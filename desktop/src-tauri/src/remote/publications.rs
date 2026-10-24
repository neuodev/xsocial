//! The org's publications on the API (api/src/publications.rs): its posts in Publora, with what
//! the API keeps of each (its idea, refs, tags, which library file each medium is). The answers
//! are packages/core's (`publications`), as the API writes them, the shapes the window's
//! commands and the MCP tools answer too.

use reqwest::Method;
use serde_json::{json, to_value};
use xsocial_core::publications::{
    NewPublication, Publication, PublicationChange, PublicationPage, Status,
};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

impl Remote {
    /// A page of the org's publications, the latest made first, of `status` when given, from
    /// the page `from` names (the previous page's `next`).
    pub async fn publications(
        &self,
        status: Option<Status>,
        from: Option<&str>,
    ) -> Result<PublicationPage, Error> {
        self.get(&query(
            "/publications",
            &[
                ("status", status.map(|status| status.as_str().to_string())),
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
