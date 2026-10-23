//! The org's tags on the API (api/src/tags.rs), read into the desktop's `Tag`, which has the
//! same fields. Any member may change them: they are the org's.

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::tags::Tag;
use crate::remote::Remote;
use crate::state::Error;

#[derive(Deserialize)]
struct Tags {
    tags: Vec<Tag>,
}

impl Remote<'_> {
    /// The org's tags, in the order they were added.
    pub async fn tags(&self) -> Result<Vec<Tag>, Error> {
        let list: Tags = self.get("/tags").await?;
        Ok(list.tags)
    }

    /// The ids of the tags ranked by interest, the highest first: what a run orders leads by.
    pub async fn ranked_tags(&self) -> Result<Vec<String>, Error> {
        Ok(ranked(self.tags().await?))
    }

    /// Adds the tag `name`, meaning `description`.
    pub async fn add_tag(&self, name: &str, description: &str) -> Result<Tag, Error> {
        let body = json!({ "name": name, "description": description });
        self.post("/tags", body).await
    }

    /// Renames the tag `id`, or changes what it means.
    pub async fn update_tag(&self, id: &str, name: &str, description: &str) -> Result<Tag, Error> {
        let body = json!({ "name": name, "description": description });
        self.put(&format!("/tags/{}", segment(id)), body).await
    }

    /// Removes the tag `id` from the org, and from every activity it was on; false when there
    /// was none.
    pub async fn remove_tag(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/tags/{}", segment(id))).await
    }

    /// Ranks the tags `ids`, the highest first; the others are no longer ranked. The tags after.
    pub async fn rank_tags(&self, ids: &[String]) -> Result<Vec<Tag>, Error> {
        let list: Tags = self.put("/tags/priority", json!({ "ids": ids })).await?;
        Ok(list.tags)
    }
}

/// The ids of `tags` that are ranked, the highest (priority 0) first.
///
/// `[a (1), b (none), c (0)]` → `[c, a]`
pub fn ranked(mut tags: Vec<Tag>) -> Vec<String> {
    tags.retain(|tag| tag.priority.is_some());
    tags.sort_by_key(|tag| tag.priority);
    tags.into_iter().map(|tag| tag.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, priority: Option<u32>) -> Tag {
        Tag {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            priority,
            created_at: 0,
        }
    }

    #[test]
    fn ranks_only_the_ranked_tags_highest_first() {
        let tags = vec![tag("a", Some(1)), tag("b", None), tag("c", Some(0))];

        assert_eq!(ranked(tags), ["c", "a"]);
    }
}
