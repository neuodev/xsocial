//! The MCP tools on the org's issues and their labels (docs/issues.md, §5.3): one tool per
//! `AppState` action (state/issues.rs), as the window's commands are (commands/issues.rs), so
//! Claude can do with the issues whatever the user can. A table of tools of its own,
//! `issues_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::edits::{Edit, Edited};
use xsocial_core::issues::comment::{IssueComment, IssueCommentPage};
use xsocial_core::issues::issue::{Issue, IssuePage};
use xsocial_core::issues::label::IssueLabel;

use super::{Removed, Server, message};
use crate::remote::issues::{IssueChange, IssueFilter, NewIssue};

/// How many issues a page holds when Claude asks for none.
const ISSUES_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssuesArgs {
    /// Which issues; all when left out.
    #[serde(default)]
    pub filter: IssueFilter,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many issues, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
}

/// What an agent is told sending a whole description to `update_issue`.
const WHOLE_DESCRIPTION: &str =
    "An issue's description is changed with edit_issue: give only the pieces that change.";

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditIssueArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// The changes to its description, made in turn.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateIssueArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// What changes; each part left out stays.
    pub change: IssueChange,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentsArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many comments, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentArgs {
    /// The issue's id (from list_issues) or its number: "42" for #42.
    pub issue: String,
    /// What to say, in markdown, 1 to 10,000 characters.
    pub body: String,
    /// The comment this replies to, by its id from list_issue_comments: one opening a thread on
    /// the same issue (not a reply). Leave it out to open a thread of its own.
    #[serde(default)]
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditCommentArgs {
    /// The comment's id, from list_issue_comments.
    pub id: String,
    /// Its new text, in markdown.
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentIdArgs {
    /// The comment's id, from list_issue_comments.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelNameArgs {
    /// Its name: 1 to 40 characters, unique in the org whatever its case.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameLabelArgs {
    /// The label's id, from list_issue_labels.
    pub id: String,
    /// Its new name: 1 to 40 characters, unique in the org whatever its case.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelArgs {
    /// The label's id, from list_issue_labels.
    pub id: String,
}

/// The org's issue labels, as list_issue_labels returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct IssueLabels {
    pub labels: Vec<IssueLabel>,
}

#[tool_router(router = issues_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's issues, its pieces of work, Linear-style, by status (backlog, todo, in-progress, in-review, then the closed: done, canceled), then priority (urgent, high, medium, low, none), then newest first: each with its number (#42), title, description (markdown), status, priority, assignee (a user id from list_org_members, or null), due day, labels, its `parent` (the issue it is a step of, or null), its `project` (or null), the `ideas` it carries out, its `subIssues` progress (done of all but the canceled), who made it, and when it started and completed. Keep to `statuses` (the backlog is [\"backlog\"]; what is open is backlog, todo, in-progress and in-review), `priorities`, an `assignee` (\"me\" for the user, \"none\" for no one's, or a user id), a `label`, a `parent` (\"12\" for #12's sub-issues, \"none\" for the top-level issues), a `project` (an id from list_projects, \"none\" for those of no project), or the issues holding every word of `search`. \"What's on my plate\" is assignee \"me\" with the open statuses. Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_issues(
        &self,
        Parameters(args): Parameters<IssuesArgs>,
    ) -> Result<Json<IssuePage>, String> {
        let limit = args.limit.unwrap_or(ISSUES_PAGE);
        let page = self
            .state
            .issues(&args.filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(description = "One of the org's issues, by its id or its number (\"42\" for #42).")]
    async fn get_issue(
        &self,
        Parameters(args): Parameters<IssueArgs>,
    ) -> Result<Json<Issue>, String> {
        let issue = self.state.issue(&args.issue).await.map_err(message)?;
        Ok(Json(issue))
    }

    #[tool(
        description = "Adds an issue, a piece of work for the org, made by the user and numbered the org's next (#42): a one-line `title` (what is to be done), a `description` in markdown (what it takes), a `status` (the backlog when left out), a `priority` (none when left out), an `assigneeId` (who does it: a user id from list_org_members; for a name, match it to a member's email, and ask when unsure), a `dueOn` day (\"2026-11-02\"), its `labelIds` (from list_issue_labels), a `projectId` (from list_projects) for the project it belongs to, its `ideaIds` (from list_ideas: the ideas it carries out, so the Ideas board shows who is on them), and a `parentId` (\"12\" for #12) to make it a sub-issue, a step of a larger one: break a large issue into its steps this way, one add_issue each. Returns the issue."
    )]
    async fn add_issue(
        &self,
        Parameters(issue): Parameters<NewIssue>,
    ) -> Result<Json<Issue>, String> {
        let added = self.state.add_issue(&issue).await.map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Changes an issue (by its id or its number, \"42\" for #42): its `title`, `status` (moving it to done or canceled closes it; back to an open status reopens it), `priority`, `assigneeId`, `dueOn`, all its `labelIds`, all its `ideaIds` (the ideas it carries out; to link one more, give those it has with it), its `projectId`, or its `parentId` (the issue it is a step of: never one of its own sub-issues, at most 5 levels deep), each given in place of what it had, each left out kept; null takes off an assignee, a due day, a project or a parent. Its description is changed with edit_issue, never here. Returns the issue."
    )]
    async fn update_issue(
        &self,
        Parameters(args): Parameters<UpdateIssueArgs>,
    ) -> Result<Json<Issue>, String> {
        if args.change.description.is_some() {
            return Err(WHOLE_DESCRIPTION.to_string());
        }
        let changed = self
            .state
            .update_issue(&args.issue, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Edits an issue's description (by its id or its number, \"42\" for #42), as a file is edited: each of `edits` names a piece of the description exactly as it stands now (`old`, read with get_issue; with enough around it to stand only once, or `all` for every place) and what goes in its place (`new`; empty to take it out), made in turn. Give only what changes, never the description again. To write one where there is none, a single edit with an empty `old`. A piece not there, or there more than once, is refused and nothing changes: read it again and give it exactly. Returns the changes made."
    )]
    async fn edit_issue(
        &self,
        Parameters(args): Parameters<EditIssueArgs>,
    ) -> Result<Json<Edited>, String> {
        let made = self
            .state
            .edit_issue(&args.issue, &args.edits)
            .await
            .map_err(message)?;
        Ok(Json(made))
    }

    #[tool(
        description = "Removes an issue (by its id or its number); its number is never given again. To give up on one, set its status to canceled instead. Only when the user asks to delete it."
    )]
    async fn remove_issue(
        &self,
        Parameters(args): Parameters<IssueArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_issue(&args.issue)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "A page of the threads on an issue (by its id or its number, \"42\" for #42), oldest first: each comment opening one with its `replies`, oldest first, each with its text (markdown), who wrote it (a user id from list_org_members) and when (`updatedAt` past `createdAt` once edited). Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_issue_comments(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<IssueCommentPage>, String> {
        let limit = args.limit.unwrap_or(ISSUES_PAGE);
        let page = self
            .state
            .issue_comments(&args.issue, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "Comments on an issue (by its id or its number), as the user, in markdown: the work's discussion, a question, an update. Opens a thread, or replies in one with `replyTo` (the id of the comment opening it). Only what the user asks you to say, in their voice. Returns the comment."
    )]
    async fn comment_on_issue(
        &self,
        Parameters(args): Parameters<CommentArgs>,
    ) -> Result<Json<IssueComment>, String> {
        let comment = self
            .state
            .comment_on_issue(&args.issue, &args.body, args.reply_to.as_deref())
            .await
            .map_err(message)?;
        Ok(Json(comment))
    }

    #[tool(
        description = "Puts a new text in place of one of the user's own comments (only its writer edits a comment). Returns the comment."
    )]
    async fn update_issue_comment(
        &self,
        Parameters(args): Parameters<EditCommentArgs>,
    ) -> Result<Json<IssueComment>, String> {
        let edited = self
            .state
            .edit_issue_comment(&args.id, &args.body)
            .await
            .map_err(message)?;
        Ok(Json(edited))
    }

    #[tool(
        description = "Removes a comment: the user's own, or anyone's for an org's admin. Only when the user asks."
    )]
    async fn remove_issue_comment(
        &self,
        Parameters(args): Parameters<CommentIdArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_issue_comment(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "The org's issue labels, by name: its names for kinds of issues (\"Bug\", \"Design\"), apart from the leads' tags (list_tags) and the content tags (list_content_tags)."
    )]
    async fn list_issue_labels(&self) -> Result<Json<IssueLabels>, String> {
        let labels = self.state.issue_labels().await.map_err(message)?;
        Ok(Json(IssueLabels { labels }))
    }

    #[tool(description = "Adds an issue label. Returns the label.")]
    async fn add_issue_label(
        &self,
        Parameters(args): Parameters<LabelNameArgs>,
    ) -> Result<Json<IssueLabel>, String> {
        let added = self
            .state
            .add_issue_label(&args.name)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(description = "Renames an issue label. Returns the label.")]
    async fn rename_issue_label(
        &self,
        Parameters(args): Parameters<RenameLabelArgs>,
    ) -> Result<Json<IssueLabel>, String> {
        let renamed = self
            .state
            .rename_issue_label(&args.id, &args.name)
            .await
            .map_err(message)?;
        Ok(Json(renamed))
    }

    #[tool(
        description = "Removes an issue label, and takes it off every issue that has it. Only when the user asks."
    )]
    async fn remove_issue_label(
        &self,
        Parameters(args): Parameters<LabelArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_issue_label(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use xsocial_core::issues::status::Status;

    use super::*;

    #[test]
    fn reads_an_assignee_taken_off_apart_from_one_left_out() {
        let read = |args| serde_json::from_value::<UpdateIssueArgs>(args).unwrap();

        let unassigned = read(json!({ "issue": "42", "change": { "assigneeId": null } }));
        let closed = read(json!({ "issue": "42", "change": { "status": "done" } }));

        assert_eq!(unassigned.change.assignee_id, Some(None));
        assert_eq!(closed.change.assignee_id, None, "left as it is");
        assert_eq!(closed.change.status, Some(Status::Done));
    }

    #[test]
    fn refuses_a_status_that_isnt_one() {
        let args = json!({ "issue": "42", "change": { "status": "in_progress" } });

        assert!(serde_json::from_value::<UpdateIssueArgs>(args).is_err());
    }
}
