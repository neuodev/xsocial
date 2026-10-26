//! The org's ideas, the Ideas board's groups and its content tags, on the API
//! (api/src/content/): the org's, so any member reads and changes any of them. The answers are
//! packages/core's (`ideas`), as the API writes them; what the app sends is here ([`NewIdea`],
//! [`IdeaChange`], [`IdeaFilter`]), the shapes the window's commands and the MCP tools take too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::ideas::{ContentTag, Idea, IdeaComment, IdeaCommentPage, IdeaGroup, IdeaPage};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

/// An idea to add. In JSON:
/// `{ "body": "Why we hire slowly", "groupId": null, "tagIds": ["…"], "refIds": [] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewIdea {
    /// Its text, in markdown: a few words or a whole outline, up to 20,000 characters.
    pub body: String,
    /// The group it goes on top of (an id from list_idea_groups); none for the board's first.
    #[serde(default)]
    pub group_id: Option<String>,
    /// Its content tags (ids from list_content_tags), each once, at most 20.
    #[serde(default)]
    pub tag_ids: Vec<String>,
    /// The refs that go with it (ids from list_refs), each once, at most 50.
    #[serde(default)]
    pub ref_ids: Vec<String>,
}

/// What changes of an idea: each part given replaces what it had, each left out stays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaChange {
    /// Its new text, in markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// All its content tags from now on; `[]` takes them all off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_ids: Option<Vec<String>>,
    /// All the refs that go with it from now on; `[]` unlinks them all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_ids: Option<Vec<String>>,
}

/// Which ideas a page keeps: those that hold every one given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaFilter {
    /// Only this group's (an id from list_idea_groups).
    #[serde(default)]
    pub group: Option<String>,
    /// Only those with this content tag.
    #[serde(default)]
    pub tag: Option<String>,
    /// Only those holding every one of these words, whatever their case.
    #[serde(default)]
    pub search: Option<String>,
}

#[derive(Deserialize)]
struct Groups {
    groups: Vec<IdeaGroup>,
}

#[derive(Deserialize)]
struct Tags {
    tags: Vec<ContentTag>,
}

impl Remote {
    /// Up to `limit` of the org's ideas that `filter` keeps, in the board's order, from the idea
    /// `from` on (the previous page's `next`).
    pub async fn ideas(
        &self,
        filter: &IdeaFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IdeaPage, Error> {
        self.get(&query(
            "/ideas",
            &[
                ("group", filter.group.clone()),
                ("tag", filter.tag.clone()),
                ("search", filter.search.clone()),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's idea `id`; `None` when there is no such idea.
    pub async fn idea(&self, id: &str) -> Result<Option<Idea>, Error> {
        self.maybe(&format!("/ideas/{}", segment(id))).await
    }

    /// Adds `idea`, written by the member, on top of its group.
    pub async fn add_idea(&self, idea: &NewIdea) -> Result<Idea, Error> {
        self.post("/ideas", json!(idea)).await
    }

    /// Changes what `change` gives of the idea `id`; `None` when there is no such idea.
    pub async fn update_idea(&self, id: &str, change: &IdeaChange) -> Result<Option<Idea>, Error> {
        self.put_or_missing(&format!("/ideas/{}", segment(id)), json!(change))
            .await
    }

    /// Moves the idea `id` into `group`, at `index` from its top (past the bottom, the bottom);
    /// `None` when there is no such idea.
    pub async fn place_idea(
        &self,
        id: &str,
        group: &str,
        index: u32,
    ) -> Result<Option<Idea>, Error> {
        let body = json!({ "groupId": group, "index": index });
        self.put_or_missing(&format!("/ideas/{}/place", segment(id)), body)
            .await
    }

    /// Removes the idea `id`; whether there was one.
    pub async fn remove_idea(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/ideas/{}", segment(id))).await
    }

    /// Up to `limit` of the threads on the idea `id`, oldest first, each comment opening one with
    /// its replies, from the thread opened by `from` on (the previous page's `next`); `None` when
    /// there is no such idea.
    pub async fn idea_comments(
        &self,
        id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<Option<IdeaCommentPage>, Error> {
        let path = format!("/ideas/{}/comments", segment(id));
        self.maybe(&query(
            &path,
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// Writes `body` (markdown) on the idea `id`, as the member: opening a thread, or in reply to
    /// the comment `reply_to`, one opening a thread on it.
    pub async fn comment_on_idea(
        &self,
        id: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<IdeaComment, Error> {
        let path = format!("/ideas/{}/comments", segment(id));
        self.post(&path, json!({ "body": body, "replyTo": reply_to }))
            .await
    }

    /// Puts `body` in place of the comment `id`'s, the member's own; `None` when there is no such
    /// comment.
    pub async fn edit_idea_comment(
        &self,
        id: &str,
        body: &str,
    ) -> Result<Option<IdeaComment>, Error> {
        self.put_or_missing(
            &format!("/idea-comments/{}", segment(id)),
            json!({ "body": body }),
        )
        .await
    }

    /// Removes the comment `id`, the member's own or, for an admin, anyone's, a thread's opener
    /// taking its replies; whether there was one.
    pub async fn remove_idea_comment(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/idea-comments/{}", segment(id)))
            .await
    }

    /// The board's groups, left to right: "New", "Drafting" and "Ready" for an org that has
    /// changed none.
    pub async fn idea_groups(&self) -> Result<Vec<IdeaGroup>, Error> {
        let list: Groups = self.get("/idea-groups").await?;
        Ok(list.groups)
    }

    /// Adds the group `name` on the right of the board.
    pub async fn add_idea_group(&self, name: &str) -> Result<IdeaGroup, Error> {
        self.post("/idea-groups", json!({ "name": name })).await
    }

    /// Renames the group `id`; `None` when there is no such group.
    pub async fn rename_idea_group(
        &self,
        id: &str,
        name: &str,
    ) -> Result<Option<IdeaGroup>, Error> {
        self.put_or_missing(
            &format!("/idea-groups/{}", segment(id)),
            json!({ "name": name }),
        )
        .await
    }

    /// Orders the board's groups as `ids`, left to right: every group, each once.
    pub async fn order_idea_groups(&self, ids: &[String]) -> Result<Vec<IdeaGroup>, Error> {
        let list: Groups = self
            .put("/idea-groups/order", json!({ "ids": ids }))
            .await?;
        Ok(list.groups)
    }

    /// Removes the group `id`, its ideas moved to the bottom of the first group left; whether
    /// there was one. Refused for the board's only group.
    pub async fn remove_idea_group(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/idea-groups/{}", segment(id))).await
    }

    /// The org's content tags, by name.
    pub async fn content_tags(&self) -> Result<Vec<ContentTag>, Error> {
        let list: Tags = self.get("/content-tags").await?;
        Ok(list.tags)
    }

    /// Adds the content tag `name`.
    pub async fn add_content_tag(&self, name: &str) -> Result<ContentTag, Error> {
        self.post("/content-tags", json!({ "name": name })).await
    }

    /// Renames the content tag `id`; `None` when there is no such tag.
    pub async fn rename_content_tag(
        &self,
        id: &str,
        name: &str,
    ) -> Result<Option<ContentTag>, Error> {
        self.put_or_missing(
            &format!("/content-tags/{}", segment(id)),
            json!({ "name": name }),
        )
        .await
    }

    /// Removes the content tag `id`, and takes it off every idea; whether there was one.
    pub async fn remove_content_tag(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/content-tags/{}", segment(id)))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::tests::Test;

    // A member writes ideas on the org's board, tags them, moves one and pages through them;
    // the admin sees the same board.
    #[tokio::test]
    async fn writes_tags_and_moves_ideas_on_the_orgs_board() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();

        let groups = as_omar.idea_groups().await.unwrap();
        let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
        assert_eq!(names, ["New", "Drafting", "Ready"]);
        let hiring = as_omar.add_content_tag("Hiring").await.unwrap();

        let idea = as_omar
            .add_idea(&NewIdea {
                body: "Why we hire slowly".to_string(),
                group_id: None,
                tag_ids: vec![hiring.id.clone()],
                ref_ids: Vec::new(),
            })
            .await
            .unwrap();
        assert_eq!(idea.group_id, groups[0].id);
        assert_eq!(idea.tags, std::slice::from_ref(&hiring));
        let changed = as_jane
            .update_idea(
                &idea.id,
                &IdeaChange {
                    body: Some("Why we hire slowly, and why it works".to_string()),
                    ..IdeaChange::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(changed.tags.len(), 1, "kept");
        let moved = as_jane
            .place_idea(&idea.id, &groups[2].id, 0)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(moved.group_id, groups[2].id);

        let ready = IdeaFilter {
            group: Some(groups[2].id.clone()),
            ..IdeaFilter::default()
        };
        let page = as_jane.ideas(&ready, None, 50).await.unwrap();
        assert_eq!(page.ideas.len(), 1);
        assert_eq!(page.next, None);
        assert!(as_jane.idea("no-such-idea").await.unwrap().is_none());
        assert!(as_omar.remove_content_tag(&hiring.id).await.unwrap());
        assert!(
            as_omar
                .idea(&idea.id)
                .await
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );
        assert!(as_omar.remove_idea(&idea.id).await.unwrap());
        assert!(!as_omar.remove_idea(&idea.id).await.unwrap());
    }

    // Members comment on an idea in threads, a reply in the thread of the comment it answers;
    // only its writer edits a comment, and an admin removes anyone's.
    #[tokio::test]
    async fn comments_on_an_idea_in_threads() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();
        let idea = as_jane
            .add_idea(&NewIdea {
                body: "Why we hire slowly".to_string(),
                group_id: None,
                tag_ids: Vec::new(),
                ref_ids: Vec::new(),
            })
            .await
            .unwrap();

        let said = as_omar
            .comment_on_idea(&idea.id, "Lead with the number.", None)
            .await
            .unwrap();
        let reply = as_jane
            .comment_on_idea(&idea.id, "Agreed.", Some(&said.id))
            .await
            .unwrap();
        assert_eq!(reply.parent_id.as_deref(), Some(said.id.as_str()));
        let thread = as_jane
            .idea_comments(&idea.id, None, 50)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(thread.comments.len(), 1);
        assert_eq!(thread.comments[0].replies.len(), 1);
        assert!(as_jane.edit_idea_comment(&said.id, "Mine").await.is_err());
        let edited = as_omar
            .edit_idea_comment(&said.id, "Lead with the number, then why.")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(edited.body, "Lead with the number, then why.");
        assert!(
            as_jane.remove_idea_comment(&said.id).await.unwrap(),
            "an admin"
        );
        assert!(
            as_jane
                .idea_comments("no-such-idea", None, 50)
                .await
                .unwrap()
                .is_none()
        );
    }
}
