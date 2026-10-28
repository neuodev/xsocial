//! The org's issues and their labels, on the API (api/src/issues/): the org's, so any member
//! reads and changes any of them. The answers are packages/core's (`issues`), as the API writes
//! them; what the app sends is here ([`NewIssue`], [`IssueChange`], [`IssueFilter`]), the shapes
//! the window's commands and the MCP tools take too. An issue is named by its id or its number
//! ("42"), as the API's paths take either.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::issues::comment::{IssueComment, IssueCommentPage};
use xsocial_core::issues::issue::{Issue, IssuePage};
use xsocial_core::issues::label::IssueLabel;
use xsocial_core::issues::priority::Priority;
use xsocial_core::issues::status::Status;

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

/// An issue to add. In JSON: `{ "title": "Draft the hiring post", "status": "todo",
/// "priority": "high", "assigneeId": "<user>", "dueOn": "2026-11-02", "labelIds": ["…"] }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewIssue {
    /// One line, up to 255 characters: what is to be done.
    pub title: String,
    /// What it takes, in markdown, up to 20,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Where it starts; the backlog when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// How urgent it is; none when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// The member who has it (a user id from list_org_members); no one when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee_id: Option<String>,
    /// When it is due, a day: "2026-11-02".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_on: Option<String>,
    /// Its labels (ids from list_issue_labels), each once, at most 20.
    #[serde(default)]
    pub label_ids: Vec<String>,
    /// The issue it is a step of, by its id or its number ("12"), making it a sub-issue; a
    /// top-level issue when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The project it belongs to (an id from list_projects); none when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// The ideas it carries out (ids from list_ideas), each once, at most 20.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub idea_ids: Vec<String>,
}

/// What changes of an issue: each part given replaces what it had, each left out stays; `null`
/// takes off a description, an assignee or a due day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its new description, in markdown; null (or blank) for none. Written whole by the window
    /// only: left out of the schema MCP clients read, as an agent changes a description by its
    /// edits (`edit_issue`), never by sending it all again.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(skip)]
    pub description: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// The member who has it from now on (a user id from list_org_members); null for no one.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub assignee_id: Option<Option<String>>,
    /// When it is due from now on, a day ("2026-11-02"); null for never.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub due_on: Option<Option<String>>,
    /// All its labels from now on; `[]` takes them all off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_ids: Option<Vec<String>>,
    /// The issue it is a step of from now on, by its id or its number ("12"); null makes it a
    /// top-level issue. Never one of its own sub-issues, never more than 5 levels deep.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub parent_id: Option<Option<String>>,
    /// The project it belongs to from now on (an id from list_projects); null for none.
    #[serde(
        default,
        deserialize_with = "xsocial_core::given::given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    pub project_id: Option<Option<String>>,
    /// All the ideas it carries out from now on (ids from list_ideas); `[]` unlinks them all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idea_ids: Option<Vec<String>>,
}

/// Which issues a page keeps: those that hold every one given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueFilter {
    /// Only those of one of these statuses; any when empty. The open ones are backlog, todo,
    /// in-progress and in-review; the closed, done and canceled.
    #[serde(default)]
    pub statuses: Vec<Status>,
    /// Only those of one of these priorities; any when empty.
    #[serde(default)]
    pub priorities: Vec<Priority>,
    /// Only those of "me" (the member asking), of "none" (no one's), or of a member (a user id
    /// from list_org_members).
    #[serde(default)]
    pub assignee: Option<String>,
    /// Only those with this label (an id from list_issue_labels).
    #[serde(default)]
    pub label: Option<String>,
    /// Only the sub-issues right under this issue (its id or its number), or "none" for the
    /// top-level issues alone.
    #[serde(default)]
    pub parent: Option<String>,
    /// Only this project's issues (an id from list_projects), or "none" for those of no project.
    #[serde(default)]
    pub project: Option<String>,
    /// Only those holding every one of these words in their title or description, whatever
    /// their case.
    #[serde(default)]
    pub search: Option<String>,
}

#[derive(Deserialize)]
struct Labels {
    labels: Vec<IssueLabel>,
}

impl Remote {
    /// Up to `limit` of the org's issues that `filter` keeps, in the lists' order (by status,
    /// then priority, then newest first), from the issue `from` on (the previous page's `next`).
    pub async fn issues(
        &self,
        filter: &IssueFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<IssuePage, Error> {
        self.get(&query(
            "/issues",
            &[
                ("status", listed(filter.statuses.iter().map(|s| s.as_str()))),
                (
                    "priority",
                    listed(filter.priorities.iter().map(|p| p.as_str())),
                ),
                ("assignee", filter.assignee.clone()),
                ("label", filter.label.clone()),
                ("parent", filter.parent.clone()),
                ("project", filter.project.clone()),
                ("search", filter.search.clone()),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's issue `key` (its id, or its number: "42"); `None` when there is no such issue.
    pub async fn issue(&self, key: &str) -> Result<Option<Issue>, Error> {
        self.maybe(&format!("/issues/{}", segment(key))).await
    }

    /// Adds `issue`, made by the member, numbered the org's next.
    pub async fn add_issue(&self, issue: &NewIssue) -> Result<Issue, Error> {
        self.post("/issues", json!(issue)).await
    }

    /// Changes what `change` gives of the issue `key`; `None` when there is no such issue.
    pub async fn update_issue(
        &self,
        key: &str,
        change: &IssueChange,
    ) -> Result<Option<Issue>, Error> {
        self.put_or_missing(&format!("/issues/{}", segment(key)), json!(change))
            .await
    }

    /// Removes the issue `key`; whether there was one.
    pub async fn remove_issue(&self, key: &str) -> Result<bool, Error> {
        self.removed(&format!("/issues/{}", segment(key))).await
    }

    /// Up to `limit` of the threads on the issue `key`, oldest first, each comment opening one with
    /// its replies, from the thread opened by `from` on (the previous page's `next`); `None` when
    /// there is no such issue.
    pub async fn issue_comments(
        &self,
        key: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<Option<IssueCommentPage>, Error> {
        let path = format!("/issues/{}/comments", segment(key));
        self.maybe(&query(
            &path,
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// Writes `body` (markdown) on the issue `key`, as the member: opening a thread, or in reply to
    /// the comment `reply_to`, one opening a thread on it.
    pub async fn comment_on_issue(
        &self,
        key: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<IssueComment, Error> {
        let path = format!("/issues/{}/comments", segment(key));
        self.post(&path, json!({ "body": body, "replyTo": reply_to }))
            .await
    }

    /// Puts `body` in place of the comment `id`'s, the member's own; `None` when there is no such
    /// comment.
    pub async fn edit_issue_comment(
        &self,
        id: &str,
        body: &str,
    ) -> Result<Option<IssueComment>, Error> {
        self.put_or_missing(
            &format!("/issue-comments/{}", segment(id)),
            json!({ "body": body }),
        )
        .await
    }

    /// Removes the comment `id`, the member's own or, for an admin, anyone's; whether there was
    /// one.
    pub async fn remove_issue_comment(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/issue-comments/{}", segment(id)))
            .await
    }

    /// The org's issue labels, by name.
    pub async fn issue_labels(&self) -> Result<Vec<IssueLabel>, Error> {
        let list: Labels = self.get("/issue-labels").await?;
        Ok(list.labels)
    }

    /// Adds the label `name`.
    pub async fn add_issue_label(&self, name: &str) -> Result<IssueLabel, Error> {
        self.post("/issue-labels", json!({ "name": name })).await
    }

    /// Renames the label `id`; `None` when there is no such label.
    pub async fn rename_issue_label(
        &self,
        id: &str,
        name: &str,
    ) -> Result<Option<IssueLabel>, Error> {
        self.put_or_missing(
            &format!("/issue-labels/{}", segment(id)),
            json!({ "name": name }),
        )
        .await
    }

    /// Removes the label `id`, and takes it off every issue; whether there was one.
    pub async fn remove_issue_label(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/issue-labels/{}", segment(id)))
            .await
    }
}

/// `texts` comma-separated, as the API's filters take several values; none for none, so the
/// filter is left out.
///
///   ["todo", "in-progress"] → "todo,in-progress"; [] → none
fn listed<'a>(texts: impl Iterator<Item = &'a str>) -> Option<String> {
    let texts: Vec<&str> = texts.collect();
    (!texts.is_empty()).then(|| texts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::tests::Test;

    #[test]
    fn lists_several_values_comma_separated_and_none_as_none() {
        assert_eq!(
            listed(["todo", "in-progress"].into_iter()),
            Some("todo,in-progress".to_string())
        );
        assert_eq!(listed(std::iter::empty()), None);
    }

    #[test]
    fn sends_only_what_changes_and_null_for_what_is_taken_off() {
        let change = IssueChange {
            status: Some(Status::Done),
            assignee_id: Some(None),
            ..IssueChange::default()
        };

        assert_eq!(
            serde_json::to_value(&change).unwrap(),
            json!({ "status": "done", "assigneeId": null })
        );
    }

    // A member makes issues, labels one, assigns another to the admin, finds them by status,
    // assignee and number, changes and removes them.
    #[tokio::test]
    async fn makes_labels_finds_and_changes_the_orgs_issues() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();
        let jane_id = jane
            .members(as_jane.org())
            .await
            .unwrap()
            .into_iter()
            .find(|member| member.email == test.email("jane"))
            .unwrap()
            .user_id;

        let bug = as_omar.add_issue_label("Bug").await.unwrap();
        let first = as_omar
            .add_issue(&NewIssue {
                title: "The form breaks".to_string(),
                label_ids: vec![bug.id.clone()],
                ..NewIssue::default()
            })
            .await
            .unwrap();
        assert_eq!(first.number, 1);
        assert_eq!(first.status, Status::Backlog);
        assert_eq!(first.labels, std::slice::from_ref(&bug));
        let second = as_omar
            .add_issue(&NewIssue {
                title: "Draft the hiring post".to_string(),
                status: Some(Status::Todo),
                priority: Some(Priority::High),
                assignee_id: Some(jane_id),
                ..NewIssue::default()
            })
            .await
            .unwrap();

        let step = as_omar
            .add_issue(&NewIssue {
                title: "Reproduce it".to_string(),
                parent_id: Some("1".to_string()),
                ..NewIssue::default()
            })
            .await
            .unwrap();
        assert_eq!(step.parent.map(|parent| parent.number), Some(1));
        let under_first = IssueFilter {
            parent: Some("1".to_string()),
            ..IssueFilter::default()
        };
        let steps = as_jane.issues(&under_first, None, 50).await.unwrap();
        assert_eq!(steps.issues.len(), 1);

        let mine = IssueFilter {
            assignee: Some("me".to_string()),
            statuses: vec![Status::Todo, Status::InProgress],
            ..IssueFilter::default()
        };
        let page = as_jane.issues(&mine, None, 50).await.unwrap();
        let ids: Vec<&str> = page.issues.iter().map(|issue| issue.id.as_str()).collect();
        assert_eq!(ids, [second.id.as_str()]);
        assert_eq!(as_jane.issue("2").await.unwrap(), Some(second.clone()));

        let done = as_jane
            .update_issue(
                "2",
                &IssueChange {
                    status: Some(Status::Done),
                    assignee_id: Some(None),
                    ..IssueChange::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert!(done.completed_at.is_some());
        assert_eq!(done.assignee_id, None);
        assert_eq!(done.priority, Priority::High, "kept");

        // Comments: written, read oldest first, replied to in their thread, edited by their writer
        // alone.
        let said = as_omar.comment_on_issue("2", "On it", None).await.unwrap();
        as_jane.comment_on_issue("2", "Thanks", None).await.unwrap();
        let reply = as_jane
            .comment_on_issue("2", "By Friday?", Some(&said.id))
            .await
            .unwrap();
        assert_eq!(reply.parent_id.as_deref(), Some(said.id.as_str()));
        let thread = as_jane
            .issue_comments("2", None, 50)
            .await
            .unwrap()
            .unwrap();
        let bodies: Vec<&str> = thread.comments.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(bodies, ["On it", "Thanks"]);
        let replies: Vec<&str> = thread.comments[0]
            .replies
            .iter()
            .map(|c| c.body.as_str())
            .collect();
        assert_eq!(replies, ["By Friday?"]);
        assert!(as_jane.edit_issue_comment(&said.id, "Mine").await.is_err());
        let edited = as_omar
            .edit_issue_comment(&said.id, "On it, today")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(edited.body, "On it, today");
        assert!(
            as_jane.remove_issue_comment(&said.id).await.unwrap(),
            "an admin"
        );
        assert!(
            as_jane
                .issue_comments("999", None, 50)
                .await
                .unwrap()
                .is_none()
        );

        assert!(as_jane.issue("no-such-issue").await.unwrap().is_none());
        assert!(as_omar.remove_issue_label(&bug.id).await.unwrap());
        assert!(
            as_omar
                .issue(&first.id)
                .await
                .unwrap()
                .unwrap()
                .labels
                .is_empty()
        );
        assert!(as_omar.remove_issue(&first.id).await.unwrap());
        assert!(!as_omar.remove_issue(&first.id).await.unwrap());
    }
}
