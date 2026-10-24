//! The org's refs on the API (api/src/refs.rs): what its members save to learn from for their
//! own posts, LinkedIn posts, links, texts and images, each with one note and its content tags.
//! The answers are packages/core's (`refs`), as the API writes them; what the app asks with is
//! here ([`RefFilter`]), the shape the window's commands and the MCP tools take too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::refs::RefChange;

use crate::cloud::segment;
use crate::models::refs::{Kind, NewRefs, Post, Ref, RefPage};
use crate::remote::{Remote, query};
use crate::state::Error;

/// The most posts one request asks about (api/src/refs.rs).
pub const MAX_ASKED: usize = 100;

/// Which refs a page keeps: those that hold every one given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefFilter {
    /// Only LinkedIn posts (`linkedin-post`), links (`link`), texts (`text`) or images (`image`).
    #[serde(default)]
    pub kind: Option<Kind>,
    /// Only those with this content tag (an id from list_content_tags).
    #[serde(default)]
    pub tag: Option<String>,
    /// Only those holding every one of these words in their text, title, site, author, note,
    /// address or source.
    #[serde(default)]
    pub search: Option<String>,
}

#[derive(Deserialize)]
struct Refs {
    refs: Vec<Ref>,
}

#[derive(Deserialize)]
struct Page {
    text: String,
}

impl Remote {
    /// Up to `limit` of the org's refs that `filter` keeps, the latest saved first, from the ref
    /// `from` on (the previous page's `next`).
    pub async fn refs(
        &self,
        filter: &RefFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<RefPage, Error> {
        self.get(&query(
            "/refs",
            &[
                ("kind", filter.kind.map(|kind| kind.as_str().to_string())),
                ("tag", filter.tag.clone()),
                ("search", filter.search.clone()),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's ref `id`; `None` when it has none.
    pub async fn found_ref(&self, id: &str) -> Result<Option<Ref>, Error> {
        self.maybe(&format!("/refs/{}", segment(id))).await
    }

    /// The text of the page the link `id` was saved with; `None` for no such ref, or one with no
    /// page kept (a post, a text, a page that couldn't be read).
    pub async fn ref_page(&self, id: &str) -> Result<Option<String>, Error> {
        let page: Option<Page> = self.maybe(&format!("/refs/{}/page", segment(id))).await?;
        Ok(page.map(|page| page.text))
    }

    /// Saves `post` as one of the org's refs; one saved already is brought up to date.
    pub async fn save_ref(&self, post: &Post) -> Result<Ref, Error> {
        let body = serde_json::to_value(post)
            .map_err(|error| Error(format!("the post can't be sent ({error})")))?;
        self.post("/refs", body).await
    }

    /// Saves `refs` (activities, links read, texts, images of the library) at once, with their
    /// tags; the refs saved, in the order given.
    pub async fn add_refs(&self, refs: &NewRefs) -> Result<Vec<Ref>, Error> {
        let body = serde_json::to_value(refs)
            .map_err(|error| Error(format!("the refs can't be sent ({error})")))?;
        let answer: Refs = self.post("/refs/add", body).await?;
        Ok(answer.refs)
    }

    /// Changes what `change` gives of the image ref `id` (its title, address, source); `None` for
    /// no such ref, or one that isn't an image's.
    pub async fn change_ref(&self, id: &str, change: &RefChange) -> Result<Option<Ref>, Error> {
        let body = serde_json::to_value(change)
            .map_err(|error| Error(format!("the change can't be sent ({error})")))?;
        self.put_or_missing(&format!("/refs/{}", segment(id)), body)
            .await
    }

    /// The refs among the posts `urns`, [`MAX_ASKED`] a request, in their order.
    pub async fn refs_among(&self, urns: &[String]) -> Result<Vec<Ref>, Error> {
        // Asked a hundred at a time: 250 URNs are three requests, of 100, 100 and 50.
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

    /// Gives the ref `id` the content tags `tag_ids`, in place of those it had; `None` for an
    /// unknown id.
    pub async fn tag_ref(&self, id: &str, tag_ids: &[String]) -> Result<Option<Ref>, Error> {
        let path = format!("/refs/{}/tags", segment(id));
        self.put_or_missing(&path, json!({ "tagIds": tag_ids }))
            .await
    }

    /// Forgets the ref `id`, a link's page with it; false when there was none.
    pub async fn remove_ref(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/refs/{}", segment(id))).await
    }
}
