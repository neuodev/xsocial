//! The MCP tools on the org's ideas, the Ideas board's groups and its content tags
//! (docs/content.md, §5): one tool per `AppState` action (state/content.rs), as the window's
//! commands are (commands/content.rs), so Claude can do on the board whatever the user can. A
//! table of tools of its own, `content_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::edits::{Edit, Edited};
use xsocial_core::ideas::{ContentTag, Idea, IdeaComment, IdeaCommentPage, IdeaGroup, IdeaPage};

use super::{Removed, Server, message};
use crate::remote::ideas::{IdeaChange, IdeaFilter, NewIdea};

/// How many ideas a page holds when Claude asks for none.
const IDEAS_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeasArgs {
    /// Only this group's ideas (an id from list_idea_groups).
    #[serde(default)]
    pub group: Option<String>,
    /// Only those with this content tag (an id from list_content_tags).
    #[serde(default)]
    pub tag: Option<String>,
    /// Only those holding every one of these words, whatever their case.
    #[serde(default)]
    pub search: Option<String>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many ideas, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaArgs {
    /// The idea's id, from list_ideas.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditIdeaArgs {
    /// The idea's id, from list_ideas.
    pub id: String,
    /// The changes to its text, made in turn.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateIdeaArgs {
    /// The idea's id, from list_ideas.
    pub id: String,
    /// All its content tags from now on; `[]` takes them all off.
    #[serde(default)]
    pub tag_ids: Option<Vec<String>>,
    /// All the refs that go with it from now on; `[]` unlinks them all.
    #[serde(default)]
    pub ref_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveIdeaArgs {
    /// The idea's id, from list_ideas.
    pub id: String,
    /// The group it goes into (an id from list_idea_groups), its own or another.
    pub group_id: String,
    /// Where in the group, from its top: 0 is the top; past the bottom is the bottom.
    pub index: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NameArgs {
    /// Its name: 1 to 40 characters, unique in the org whatever its case.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameArgs {
    pub id: String,
    /// Its new name: 1 to 40 characters, unique in the org whatever its case.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrderArgs {
    /// Every group's id (from list_idea_groups), each once, left to right.
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaCommentsArgs {
    /// The idea's id, from list_ideas.
    pub idea: String,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many threads, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaCommentArgs {
    /// The idea's id, from list_ideas.
    pub idea: String,
    /// What to say, in markdown, 1 to 10,000 characters.
    pub body: String,
    /// The comment this replies to, by its id from list_idea_comments: one opening a thread on
    /// the same idea (not a reply). Leave it out to open a thread of its own.
    #[serde(default)]
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditIdeaCommentArgs {
    /// The comment's id, from list_idea_comments.
    pub id: String,
    /// Its new text, in markdown.
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaCommentIdArgs {
    /// The comment's id, from list_idea_comments.
    pub id: String,
}

/// How many of an idea's threads list_idea_comments gives when not told.
const COMMENTS_PAGE: u32 = 50;

/// The board's groups, as list_idea_groups returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct IdeaGroups {
    pub groups: Vec<IdeaGroup>,
}

/// The org's content tags, as list_content_tags returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ContentTags {
    pub tags: Vec<ContentTag>,
}

#[tool_router(router = content_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's ideas, what its members mean to write about, in the Ideas board's order (by group left to right, then top to bottom): each with its text (markdown), group, place in it, who wrote it, its content tags, the refs that go with it (refIds; read them with list_refs) and the issues that carry it out (`issues`: number, title, status and assignee, so who is on it; link one with add_issue or update_issue's `ideaIds`). Keep to a `group`, a `tag`, or the ideas holding every word of `search`. Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_ideas(
        &self,
        Parameters(args): Parameters<IdeasArgs>,
    ) -> Result<Json<IdeaPage>, String> {
        let filter = IdeaFilter {
            group: args.group,
            tag: args.tag,
            search: args.search,
        };
        let limit = args.limit.unwrap_or(IDEAS_PAGE);
        let page = self
            .state
            .ideas(&filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(description = "One of the org's ideas, by its id.")]
    async fn get_idea(&self, Parameters(args): Parameters<IdeaArgs>) -> Result<Json<Idea>, String> {
        let idea = self.state.idea(&args.id).await.map_err(message)?;
        Ok(Json(idea))
    }

    #[tool(
        description = "Adds an idea to the org's Ideas board, on top of a group (the board's first when none is given), written by the user: a few words or a whole outline in markdown, up to 20,000 characters, with its content tags and the refs it comes from, each once. Returns the idea. For anything worth writing about later: the user's own thought, or one drawn from a ref or a lead's activity."
    )]
    async fn add_idea(&self, Parameters(idea): Parameters<NewIdea>) -> Result<Json<Idea>, String> {
        let added = self.state.add_idea(&idea).await.map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Changes an idea's content tags, or the refs that go with it, all of each given in place of what it had, each left out kept. Its text is changed with edit_idea, never here. Returns the idea."
    )]
    async fn update_idea(
        &self,
        Parameters(args): Parameters<UpdateIdeaArgs>,
    ) -> Result<Json<Idea>, String> {
        let change = IdeaChange {
            body: None,
            tag_ids: args.tag_ids,
            ref_ids: args.ref_ids,
        };
        let changed = self
            .state
            .update_idea(&args.id, &change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Edits an idea's text (markdown), as a file is edited: each of `edits` names a piece of it exactly as it stands now (`old`, read with get_idea; with enough around it to stand only once, or `all` for every place) and what goes in its place (`new`; empty to take it out), made in turn. Give only what changes, never the text again. A piece not there, or there more than once, is refused and nothing changes: read it again and give it exactly. Returns the changes made."
    )]
    async fn edit_idea(
        &self,
        Parameters(args): Parameters<EditIdeaArgs>,
    ) -> Result<Json<Edited>, String> {
        let made = self
            .state
            .edit_idea(&args.id, &args.edits)
            .await
            .map_err(message)?;
        Ok(Json(made))
    }

    #[tool(
        description = "Moves an idea on the board: into a group (its own or another) at `index` from the group's top, 0 the top, past the bottom the bottom. Returns the idea."
    )]
    async fn move_idea(
        &self,
        Parameters(args): Parameters<MoveIdeaArgs>,
    ) -> Result<Json<Idea>, String> {
        let moved = self
            .state
            .move_idea(&args.id, &args.group_id, args.index)
            .await
            .map_err(message)?;
        Ok(Json(moved))
    }

    #[tool(description = "Removes an idea from the board. Only when the user asks.")]
    async fn remove_idea(
        &self,
        Parameters(args): Parameters<IdeaArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_idea(&args.id).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "A page of the threads on an idea, oldest first: each comment opening one with its `replies`, oldest first, each with its text (markdown), who wrote it (a user id from list_org_members) and when (`updatedAt` past `createdAt` once edited). The members' discussion of what to write. Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_idea_comments(
        &self,
        Parameters(args): Parameters<IdeaCommentsArgs>,
    ) -> Result<Json<IdeaCommentPage>, String> {
        let limit = args.limit.unwrap_or(COMMENTS_PAGE);
        let page = self
            .state
            .idea_comments(&args.idea, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "Comments on an idea, as the user, in markdown: feedback on it, a question, what to change. Opens a thread, or replies in one with `replyTo` (the id of the comment opening it). Only what the user asks you to say, in their voice. Returns the comment."
    )]
    async fn comment_on_idea(
        &self,
        Parameters(args): Parameters<IdeaCommentArgs>,
    ) -> Result<Json<IdeaComment>, String> {
        let comment = self
            .state
            .comment_on_idea(&args.idea, &args.body, args.reply_to.as_deref())
            .await
            .map_err(message)?;
        Ok(Json(comment))
    }

    #[tool(
        description = "Puts a new text in place of one of the user's own comments on an idea (only its writer edits a comment). Returns the comment."
    )]
    async fn update_idea_comment(
        &self,
        Parameters(args): Parameters<EditIdeaCommentArgs>,
    ) -> Result<Json<IdeaComment>, String> {
        let edited = self
            .state
            .edit_idea_comment(&args.id, &args.body)
            .await
            .map_err(message)?;
        Ok(Json(edited))
    }

    #[tool(
        description = "Removes a comment on an idea, a thread's opener taking its replies: the user's own, or anyone's for an org's admin. Only when the user asks."
    )]
    async fn remove_idea_comment(
        &self,
        Parameters(args): Parameters<IdeaCommentIdArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_idea_comment(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "The Ideas board's groups, left to right, each with how many ideas it holds: \"New\", \"Drafting\" and \"Ready\" for an org that has changed none."
    )]
    async fn list_idea_groups(&self) -> Result<Json<IdeaGroups>, String> {
        let groups = self.state.idea_groups().await.map_err(message)?;
        Ok(Json(IdeaGroups { groups }))
    }

    #[tool(description = "Adds a group on the right of the Ideas board. Returns the group.")]
    async fn add_idea_group(
        &self,
        Parameters(args): Parameters<NameArgs>,
    ) -> Result<Json<IdeaGroup>, String> {
        let added = self
            .state
            .add_idea_group(&args.name)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(description = "Renames a group of the Ideas board. Returns the group.")]
    async fn rename_idea_group(
        &self,
        Parameters(args): Parameters<RenameArgs>,
    ) -> Result<Json<IdeaGroup>, String> {
        let renamed = self
            .state
            .rename_idea_group(&args.id, &args.name)
            .await
            .map_err(message)?;
        Ok(Json(renamed))
    }

    #[tool(
        description = "Orders the Ideas board's groups, left to right, as `ids`: every group, each once. Returns the groups, as ordered."
    )]
    async fn reorder_idea_groups(
        &self,
        Parameters(args): Parameters<OrderArgs>,
    ) -> Result<Json<IdeaGroups>, String> {
        let groups = self
            .state
            .order_idea_groups(&args.ids)
            .await
            .map_err(message)?;
        Ok(Json(IdeaGroups { groups }))
    }

    #[tool(
        description = "Removes a group from the Ideas board; its ideas go to the bottom of the first group left, in their order. The board keeps at least one group. Only when the user asks."
    )]
    async fn remove_idea_group(
        &self,
        Parameters(args): Parameters<IdArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_idea_group(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "The org's content tags, by name: its own tags for its ideas (and in time its refs, assets and posts), apart from the activity tags of list_tags."
    )]
    async fn list_content_tags(&self) -> Result<Json<ContentTags>, String> {
        let tags = self.state.content_tags().await.map_err(message)?;
        Ok(Json(ContentTags { tags }))
    }

    #[tool(description = "Adds a content tag. Returns the tag.")]
    async fn add_content_tag(
        &self,
        Parameters(args): Parameters<NameArgs>,
    ) -> Result<Json<ContentTag>, String> {
        let added = self
            .state
            .add_content_tag(&args.name)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(description = "Renames a content tag. Returns the tag.")]
    async fn rename_content_tag(
        &self,
        Parameters(args): Parameters<RenameArgs>,
    ) -> Result<Json<ContentTag>, String> {
        let renamed = self
            .state
            .rename_content_tag(&args.id, &args.name)
            .await
            .map_err(message)?;
        Ok(Json(renamed))
    }

    #[tool(
        description = "Removes a content tag, and takes it off every idea that has it. Only when the user asks."
    )]
    async fn remove_content_tag(
        &self,
        Parameters(args): Parameters<IdArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_content_tag(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::state::tests::cloud_app;

    // Claude works the board through the tools as the user does in the window: tags an idea,
    // adds it, finds it by its words, moves it, and each change tells the window.
    #[tokio::test]
    async fn works_the_ideas_board_through_the_tools() {
        let (state, refreshes) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        let Json(groups) = server.list_idea_groups().await.unwrap();
        let ready = groups.groups[2].id.clone();
        let Json(hiring) = server
            .add_content_tag(Parameters(NameArgs {
                name: "Hiring".into(),
            }))
            .await
            .unwrap();
        let Json(idea) = server
            .add_idea(Parameters(NewIdea {
                body: "Why we hire slowly".into(),
                group_id: None,
                tag_ids: vec![hiring.id],
                ref_ids: Vec::new(),
            }))
            .await
            .unwrap();
        let Json(found) = server
            .list_ideas(Parameters(IdeasArgs {
                group: None,
                tag: None,
                search: Some("HIRE".into()),
                cursor: None,
                limit: None,
            }))
            .await
            .unwrap();
        let Json(moved) = server
            .move_idea(Parameters(MoveIdeaArgs {
                id: idea.id.clone(),
                group_id: ready.clone(),
                index: 0,
            }))
            .await
            .unwrap();

        assert_eq!(found.ideas, std::slice::from_ref(&idea));
        assert_eq!(moved.group_id, ready);
        assert_eq!(moved.tags[0].name, "Hiring");
        assert!(
            server
                .get_idea(Parameters(IdeaArgs {
                    id: "no-such-idea".into()
                }))
                .await
                .is_err()
        );
        assert_eq!(*refreshes.lock().unwrap(), 3);
    }
}
