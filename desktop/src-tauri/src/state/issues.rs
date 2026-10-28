//! The actions on the org's issues and their labels (docs/issues.md): each lives once, here, on
//! `AppState`; the window's commands (commands/issues.rs) and the MCP tools (mcp/issues.rs) are
//! thin wrappers over them. An `impl AppState` of its own, beside state.rs's, so the issues'
//! actions read together, as remote/issues.rs holds their routes.
//!
//! Each change tells the window at once (`notify`), as the API also tells every desktop of the
//! org once it lands. An issue is named by its id or its number ("42").

use xsocial_core::issues::comment::{IssueComment, IssueCommentPage};
use xsocial_core::issues::issue::{Issue, IssuePage};
use xsocial_core::issues::label::IssueLabel;

use xsocial_core::edits::{Edit, Edited, edited};

use super::{AppState, Error, Topic, written};
use crate::remote::issues::{IssueChange, IssueFilter, NewIssue};

/// The most issues a page holds: a list's screenful, or what Claude reads at once.
pub const MAX_ISSUES_PAGE: u32 = 100;

/// What an issue's write changes: the issues, and the ideas, whose cards show their issues'
/// status and who has them (as `xsocial_core::changes::topics_of` names it for the API's).
const ISSUES_AND_IDEAS: [Topic; 2] = [Topic::Issues, Topic::Ideas];

impl AppState {
    /// Up to `limit` (at most [`MAX_ISSUES_PAGE`]) of the org's issues that `filter` keeps, in
    /// the lists' order (by status, then priority, then newest first), from the issue `from` on
    /// (the previous page's `next`).
    pub async fn issues(
        &self,
        filter: &IssueFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IssuePage, Error> {
        let limit = limit.clamp(1, MAX_ISSUES_PAGE);
        self.account.remote()?.issues(filter, from, limit).await
    }

    /// The org's issue `key`: its id, or its number ("42").
    pub async fn issue(&self, key: &str) -> Result<Issue, Error> {
        self.account
            .remote()?
            .issue(key)
            .await?
            .ok_or_else(no_such_issue)
    }

    /// Adds `issue`, made by the member, numbered the org's next (the backlog when no status is
    /// given).
    pub async fn add_issue(&self, issue: &NewIssue) -> Result<Issue, Error> {
        let added = self.account.remote()?.add_issue(issue).await?;
        (self.notify)(&ISSUES_AND_IDEAS);
        Ok(added)
    }

    /// Makes `edits` to the issue `key`'s description as it stands now (read first; none is an
    /// empty one), and saves it: what an agent changes of it, the changes only (core's `edits`).
    /// The changes made, for the agent's panel; refused in words, nothing saved, when an edit
    /// names what isn't there once. Made blank, the description is taken off.
    pub async fn edit_issue(&self, key: &str, edits: &[Edit]) -> Result<Edited, Error> {
        let issue = self.issue(key).await?;
        let before = issue.description.unwrap_or_default();
        let (after, made) = edited(&before, edits).map_err(Error)?;
        let change = IssueChange {
            description: Some(written(after)),
            ..IssueChange::default()
        };
        self.update_issue(key, &change).await?;
        Ok(made)
    }

    /// Changes what `change` gives of the issue `key`, each part in place of what it had.
    pub async fn update_issue(&self, key: &str, change: &IssueChange) -> Result<Issue, Error> {
        let changed = self
            .account
            .remote()?
            .update_issue(key, change)
            .await?
            .ok_or_else(no_such_issue)?;
        (self.notify)(&ISSUES_AND_IDEAS);
        Ok(changed)
    }

    /// Removes the issue `key`; whether there was one.
    pub async fn remove_issue(&self, key: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_issue(key).await?;
        if removed {
            (self.notify)(&ISSUES_AND_IDEAS);
        }
        Ok(removed)
    }

    /// Up to `limit` (at most [`MAX_ISSUES_PAGE`]) of the comments on the issue `key`, oldest
    /// first, from the comment `from` on (the previous page's `next`).
    pub async fn issue_comments(
        &self,
        key: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IssueCommentPage, Error> {
        let limit = limit.clamp(1, MAX_ISSUES_PAGE);
        self.account
            .remote()?
            .issue_comments(key, from, limit)
            .await?
            .ok_or_else(no_such_issue)
    }

    /// Writes `body` (markdown) on the issue `key`, as the member: opening a thread, or in reply to
    /// the comment `reply_to`.
    pub async fn comment_on_issue(
        &self,
        key: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<IssueComment, Error> {
        let comment = self
            .account
            .remote()?
            .comment_on_issue(key, body, reply_to)
            .await?;
        (self.notify)(&[Topic::Issues]);
        Ok(comment)
    }

    /// Puts `body` in place of the comment `id`'s, the member's own.
    pub async fn edit_issue_comment(&self, id: &str, body: &str) -> Result<IssueComment, Error> {
        let edited = self
            .account
            .remote()?
            .edit_issue_comment(id, body)
            .await?
            .ok_or_else(|| Error("no such comment".to_string()))?;
        (self.notify)(&[Topic::Issues]);
        Ok(edited)
    }

    /// Removes the comment `id`, the member's own or, for an admin, anyone's; whether there was
    /// one.
    pub async fn remove_issue_comment(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_issue_comment(id).await?;
        if removed {
            (self.notify)(&[Topic::Issues]);
        }
        Ok(removed)
    }

    /// The org's issue labels, by name.
    pub async fn issue_labels(&self) -> Result<Vec<IssueLabel>, Error> {
        self.account.remote()?.issue_labels().await
    }

    /// Adds the label `name`.
    pub async fn add_issue_label(&self, name: &str) -> Result<IssueLabel, Error> {
        let added = self.account.remote()?.add_issue_label(name).await?;
        (self.notify)(&[Topic::IssueLabels]);
        Ok(added)
    }

    /// Renames the label `id` to `name`.
    pub async fn rename_issue_label(&self, id: &str, name: &str) -> Result<IssueLabel, Error> {
        let renamed = self
            .account
            .remote()?
            .rename_issue_label(id, name)
            .await?
            .ok_or_else(|| Error("no such label".to_string()))?;
        (self.notify)(&[Topic::IssueLabels]);
        Ok(renamed)
    }

    /// Removes the label `id`, and takes it off every issue; whether there was one. The issues
    /// it was on change too.
    pub async fn remove_issue_label(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_issue_label(id).await?;
        if removed {
            (self.notify)(&[Topic::IssueLabels, Topic::Issues]);
        }
        Ok(removed)
    }
}

fn no_such_issue() -> Error {
    Error("no such issue".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::cloud_app;
    use xsocial_core::edits::Line;

    fn edit(old: &str, new: &str) -> Edit {
        Edit {
            old: old.into(),
            new: new.into(),
            all: false,
        }
    }

    // An agent edits an issue's description by its pieces: the description saved changes there
    // only, the answer is the change as hunks; an edit naming what isn't there is refused, and
    // the description stays as it was.
    #[tokio::test]
    async fn edits_a_description_by_its_pieces() {
        let (app, _) = cloud_app().await;
        let issue = app
            .add_issue(&NewIssue {
                title: "Collect assessments".into(),
                description: Some("## Goal\nWe remind them to\nstart them.".into()),
                ..NewIssue::default()
            })
            .await
            .unwrap();

        let made = app
            .edit_issue(&issue.id, &[edit("start them.", "start and submit.")])
            .await
            .unwrap();
        let saved = app.issue(&issue.id).await.unwrap();
        assert_eq!(
            saved.description.as_deref(),
            Some("## Goal\nWe remind them to\nstart and submit.")
        );
        let hunk = made.hunks.first().unwrap();
        assert_eq!(hunk.line, 1);
        assert!(hunk.lines.contains(&Line::Removed("start them.".into())));
        assert!(
            hunk.lines
                .contains(&Line::Added("start and submit.".into()))
        );

        let refused = app
            .edit_issue(&issue.id, &[edit("no such words", "x")])
            .await
            .unwrap_err();
        assert!(refused.0.contains("isn't in it"), "{refused:?}");
        let kept = app.issue(&issue.id).await.unwrap();
        assert_eq!(kept.description, saved.description);
    }
}
