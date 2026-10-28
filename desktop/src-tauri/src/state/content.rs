//! The actions on the org's content that is ours rather than Publora's (docs/content.md, §4.1):
//! its ideas, the Ideas board's groups and its content tags. Each lives once, here, on
//! `AppState`; the window's commands (commands/content.rs) and the MCP tools (mcp/content.rs) are
//! thin wrappers over them. An `impl AppState` of its own, beside state.rs's, so the content's
//! actions read together, as remote/ideas.rs holds their routes.
//!
//! Each change tells the window at once (`notify`), as the API also tells every desktop of the
//! org once it lands.

use xsocial_core::ideas::{ContentTag, Idea, IdeaComment, IdeaCommentPage, IdeaGroup, IdeaPage};

use xsocial_core::edits::{Edit, Edited, edited};

use super::{AppState, Error, Topic};
use crate::remote::ideas::{IdeaChange, IdeaFilter, NewIdea};

/// The most ideas a page holds: a board's column, or what Claude reads at once.
pub const MAX_IDEAS_PAGE: u32 = 100;

impl AppState {
    /// Up to `limit` (at most [`MAX_IDEAS_PAGE`]) of the org's ideas that `filter` keeps, in the
    /// board's order, from the idea `from` on (the previous page's `next`).
    pub async fn ideas(
        &self,
        filter: &IdeaFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IdeaPage, Error> {
        let limit = limit.clamp(1, MAX_IDEAS_PAGE);
        self.account.remote()?.ideas(filter, from, limit).await
    }

    /// The org's idea `id`.
    pub async fn idea(&self, id: &str) -> Result<Idea, Error> {
        self.account
            .remote()?
            .idea(id)
            .await?
            .ok_or_else(no_such_idea)
    }

    /// Adds `idea`, written by the member, on top of its group (the board's first when none).
    pub async fn add_idea(&self, idea: &NewIdea) -> Result<Idea, Error> {
        let added = self.account.remote()?.add_idea(idea).await?;
        (self.notify)(&[Topic::Ideas]);
        Ok(added)
    }

    /// Makes `edits` to the idea `id`'s text as it stands now (read first), and saves it: what an
    /// agent changes of it, the changes only (core's `edits`). The changes made, for the
    /// agent's panel; refused in words, nothing saved, when an edit names what isn't there once.
    pub async fn edit_idea(&self, id: &str, edits: &[Edit]) -> Result<Edited, Error> {
        let idea = self.idea(id).await?;
        let (after, made) = edited(&idea.body, edits).map_err(Error)?;
        let change = IdeaChange {
            body: Some(after),
            ..IdeaChange::default()
        };
        self.update_idea(id, &change).await?;
        Ok(made)
    }

    /// Changes what `change` gives of the idea `id`, each part in place of what it had.
    pub async fn update_idea(&self, id: &str, change: &IdeaChange) -> Result<Idea, Error> {
        let changed = self
            .account
            .remote()?
            .update_idea(id, change)
            .await?
            .ok_or_else(no_such_idea)?;
        (self.notify)(&[Topic::Ideas]);
        Ok(changed)
    }

    /// Moves the idea `id` into `group`, at `index` from its top: 0 the top, past the bottom
    /// the bottom.
    pub async fn move_idea(&self, id: &str, group: &str, index: u32) -> Result<Idea, Error> {
        let moved = self
            .account
            .remote()?
            .place_idea(id, group, index)
            .await?
            .ok_or_else(no_such_idea)?;
        (self.notify)(&[Topic::Ideas]);
        Ok(moved)
    }

    /// Removes the idea `id`; whether there was one.
    pub async fn remove_idea(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_idea(id).await?;
        if removed {
            (self.notify)(&[Topic::Ideas]);
        }
        Ok(removed)
    }

    /// Up to `limit` (at most [`MAX_IDEAS_PAGE`]) of the threads on the idea `id`, oldest first,
    /// each with its replies, from the thread opened by `from` on (the previous page's `next`).
    pub async fn idea_comments(
        &self,
        id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IdeaCommentPage, Error> {
        let limit = limit.clamp(1, MAX_IDEAS_PAGE);
        self.account
            .remote()?
            .idea_comments(id, from, limit)
            .await?
            .ok_or_else(no_such_idea)
    }

    /// Writes `body` (markdown) on the idea `id`, as the member: opening a thread, or in reply to
    /// the comment `reply_to`.
    pub async fn comment_on_idea(
        &self,
        id: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<IdeaComment, Error> {
        let comment = self
            .account
            .remote()?
            .comment_on_idea(id, body, reply_to)
            .await?;
        (self.notify)(&[Topic::Ideas]);
        Ok(comment)
    }

    /// Puts `body` in place of the comment `id`'s, the member's own.
    pub async fn edit_idea_comment(&self, id: &str, body: &str) -> Result<IdeaComment, Error> {
        let edited = self
            .account
            .remote()?
            .edit_idea_comment(id, body)
            .await?
            .ok_or_else(|| Error("no such comment".to_string()))?;
        (self.notify)(&[Topic::Ideas]);
        Ok(edited)
    }

    /// Removes the comment `id` (the member's own, or anyone's for an admin), a thread's opener
    /// taking its replies; whether there was one.
    pub async fn remove_idea_comment(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_idea_comment(id).await?;
        if removed {
            (self.notify)(&[Topic::Ideas]);
        }
        Ok(removed)
    }

    /// The board's groups, left to right, each with how many ideas it holds.
    pub async fn idea_groups(&self) -> Result<Vec<IdeaGroup>, Error> {
        self.account.remote()?.idea_groups().await
    }

    /// Adds the group `name` on the right of the board.
    pub async fn add_idea_group(&self, name: &str) -> Result<IdeaGroup, Error> {
        let added = self.account.remote()?.add_idea_group(name).await?;
        (self.notify)(&[Topic::Ideas]);
        Ok(added)
    }

    /// Renames the group `id` to `name`.
    pub async fn rename_idea_group(&self, id: &str, name: &str) -> Result<IdeaGroup, Error> {
        let renamed = self
            .account
            .remote()?
            .rename_idea_group(id, name)
            .await?
            .ok_or_else(|| Error("no such group".to_string()))?;
        (self.notify)(&[Topic::Ideas]);
        Ok(renamed)
    }

    /// Orders the board's groups as `ids`, left to right: every group, each once.
    pub async fn order_idea_groups(&self, ids: &[String]) -> Result<Vec<IdeaGroup>, Error> {
        let ordered = self.account.remote()?.order_idea_groups(ids).await?;
        (self.notify)(&[Topic::Ideas]);
        Ok(ordered)
    }

    /// Removes the group `id`, its ideas moved to the bottom of the first group left; whether
    /// there was one. The board's only group stays.
    pub async fn remove_idea_group(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_idea_group(id).await?;
        if removed {
            (self.notify)(&[Topic::Ideas]);
        }
        Ok(removed)
    }

    /// The org's content tags, by name.
    pub async fn content_tags(&self) -> Result<Vec<ContentTag>, Error> {
        self.account.remote()?.content_tags().await
    }

    /// Adds the content tag `name`.
    pub async fn add_content_tag(&self, name: &str) -> Result<ContentTag, Error> {
        let added = self.account.remote()?.add_content_tag(name).await?;
        (self.notify)(&[Topic::ContentTags]);
        Ok(added)
    }

    /// Renames the content tag `id` to `name`.
    pub async fn rename_content_tag(&self, id: &str, name: &str) -> Result<ContentTag, Error> {
        let renamed = self
            .account
            .remote()?
            .rename_content_tag(id, name)
            .await?
            .ok_or_else(|| Error("no such tag".to_string()))?;
        (self.notify)(&[Topic::ContentTags]);
        Ok(renamed)
    }

    /// Removes the content tag `id`, and takes it off every idea; whether there was one.
    pub async fn remove_content_tag(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_content_tag(id).await?;
        if removed {
            (self.notify)(&[Topic::ContentTags]);
        }
        Ok(removed)
    }
}

fn no_such_idea() -> Error {
    Error("no such idea".to_string())
}
