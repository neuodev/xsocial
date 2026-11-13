//! The org's lead tags and company tags on the API (api/src/tagging.rs), and what each lead and
//! company is tagged with, read into the app's types (models/tagging.rs).

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::companies::Company;
use crate::models::leads::Lead;
use crate::models::tagging::{Subject, SubjectTag};
use crate::remote::Remote;
use crate::state::Error;

#[derive(Deserialize)]
struct Tags {
    tags: Vec<SubjectTag>,
}

/// Where a set's tags are: `/lead-tags`, `/company-tags`.
fn set_path(subject: Subject) -> String {
    format!("/{}-tags", subject.as_str())
}

impl Remote {
    /// The org's tags of `subject`, in the order they were added.
    pub async fn subject_tags(&self, subject: Subject) -> Result<Vec<SubjectTag>, Error> {
        let tags: Tags = self.get(&set_path(subject)).await?;
        Ok(tags.tags)
    }

    /// Adds a tag of `subject`, or the API's word for why not (a 409: one is named so already).
    pub async fn add_subject_tag(
        &self,
        subject: Subject,
        name: &str,
        description: &str,
    ) -> Result<Result<SubjectTag, String>, Error> {
        let body = json!({ "name": name, "description": description });
        self.attempt(&set_path(subject), body).await
    }

    /// Renames and redescribes the tag `id` of `subject`; `None` when there is no such tag.
    pub async fn update_subject_tag(
        &self,
        subject: Subject,
        id: &str,
        name: &str,
        description: &str,
    ) -> Result<Option<SubjectTag>, Error> {
        let path = format!("{}/{}", set_path(subject), segment(id));
        let body = json!({ "name": name, "description": description });
        self.put_or_missing(&path, body).await
    }

    /// Removes the tag `id` of `subject`, taking it off all it was on; whether there was one.
    pub async fn remove_subject_tag(&self, subject: Subject, id: &str) -> Result<bool, Error> {
        let path = format!("{}/{}", set_path(subject), segment(id));
        self.removed(&path).await
    }

    /// Sets the lead `id`'s tags to exactly `tag_ids`; `None` when there is no such lead.
    pub async fn tag_lead(&self, id: &str, tag_ids: &[String]) -> Result<Option<Lead>, Error> {
        let path = format!("/leads/{}/tags", segment(id));
        self.put_or_missing(&path, json!({ "tagIds": tag_ids }))
            .await
    }

    /// Sets the company `id`'s tags to exactly `tag_ids`; `None` when there is no such company.
    pub async fn tag_company(
        &self,
        id: &str,
        tag_ids: &[String],
    ) -> Result<Option<Company>, Error> {
        let path = format!("/companies/{}/tags", segment(id));
        self.put_or_missing(&path, json!({ "tagIds": tag_ids }))
            .await
    }
}
