//! The org's issues (routes.rs): its pieces of work, each with where it stands, how urgent it
//! is, who has it, its labels, and the issue it is a step of. An issue is named in a path, and as
//! a parent, by its id or its number (`42`).
//!
//! ```text
//! GET    /v1/orgs/<org>/issues?status=&priority=&assignee=&label=&parent=&project=&search=
//!                              &from=&limit=
//!          ?status=open, closed, or statuses, comma-separated (todo,in-progress)
//!          ?priority=urgent,high   ?assignee=me, none, or a member's id   ?label=<id>
//!          ?parent=none for the top-level issues, or an issue for its sub-issues
//!          ?project=none for those of no project, or a project's id
//! POST   /v1/orgs/<org>/issues              { "title": "Draft the hiring post",
//!                                             "description": "- why", "status": "todo",
//!                                             "priority": "high", "assigneeId": "<user>",
//!                                             "dueOn": "2026-11-02", "labelIds": ["…"],
//!                                             "parentId": "12", "projectId": "…",
//!                                             "ideaIds": ["…"] }  → 201
//! GET    /v1/orgs/<org>/issues/<id or number>
//! PUT    /v1/orgs/<org>/issues/<id or number>   any of POST's fields; what it leaves out stays,
//!                                               and null takes off a description, an assignee,
//!                                               a due day or a parent
//! DELETE /v1/orgs/<org>/issues/<id or number>   its sub-issues stay, as top-level issues
//! ```
//!
//! An issue is made in the backlog, with no priority, unless given others. A parent makes it a
//! sub-issue, never in a loop nor more than 5 levels deep (xsocial_core::issues::tree). All of it
//! is the org's: any member reads and changes any issue.

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::issues::issue::Issue;
use xsocial_core::issues::priority::Priority;
use xsocial_core::issues::status::{Stamps, Status, stamped};
use xsocial_core::issues::tree::nesting_problem;

use super::rules::{
    Key, MAX_IDEAS, MAX_LABELS, assignee_of, day_problem, description_of, in_project_of, key_of,
    parent_of, priorities_of, statuses_of, title_of,
};
use crate::Call;
use crate::content::ids_problem;
use crate::http::{self, Refusal, sentence};
use crate::models::issues::issue::{Change, Filter, NewIssue, Parent};
use crate::{orgs, random};

/// `POST /v1/orgs/<org>/issues`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Added {
    title: String,
    #[serde(default)]
    description: Option<String>,
    /// The backlog when not given.
    #[serde(default)]
    status: Option<Status>,
    /// None when not given.
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default)]
    assignee_id: Option<String>,
    #[serde(default)]
    due_on: Option<String>,
    #[serde(default)]
    label_ids: Vec<String>,
    /// The issue it is a step of, by its id or its number; top-level when not given.
    #[serde(default)]
    parent_id: Option<String>,
    /// The project it belongs to; none when not given.
    #[serde(default)]
    project_id: Option<String>,
    /// The ideas it carries out.
    #[serde(default)]
    idea_ids: Vec<String>,
}

/// `PUT /v1/orgs/<org>/issues/<id>`: what it gives changes, what it leaves out stays; `null`
/// takes off a description, an assignee, a due day or a parent.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Changed {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, deserialize_with = "http::change")]
    description: http::Change<String>,
    #[serde(default)]
    status: Option<Status>,
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default, deserialize_with = "http::change")]
    assignee_id: http::Change<String>,
    #[serde(default, deserialize_with = "http::change")]
    due_on: http::Change<String>,
    #[serde(default)]
    label_ids: Option<Vec<String>>,
    #[serde(default, deserialize_with = "http::change")]
    parent_id: http::Change<String>,
    #[serde(default, deserialize_with = "http::change")]
    project_id: http::Change<String>,
    /// All the ideas it carries out from now on; `[]` unlinks them all.
    #[serde(default)]
    idea_ids: Option<Vec<String>>,
}

/// `GET /v1/orgs/<org>/issues`: a page of the org's issues, in the lists' order (by status, then
/// priority, then newest first), kept to the statuses, priorities, assignee, label, place in the
/// tree and words asked for, each when given. A 400 for a status or priority that isn't one, or
/// a parent the org hasn't.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;

    // The filters, as asked: `?status=open&assignee=me` keeps the member's open issues.
    let status = http::query(request, "status")?;
    let statuses = statuses_of(status.as_deref()).map_err(refused)?;
    let priority = http::query(request, "priority")?;
    let priorities = priorities_of(priority.as_deref()).map_err(refused)?;
    let assignee = http::query(request, "assignee")?;
    let label = http::query(request, "label")?;
    let words = http::words(request, "search")?;

    // Where in the tree, a parent named by its number or its id read as its id: `?parent=12` →
    // the sub-issues of the issue numbered 12.
    let parent = http::query(request, "parent")?;
    let asked = parent_of(parent.as_deref());
    let under = match asked {
        Parent::Of(key) => Some(parent_id(call, org, key).await?),
        Parent::Any | Parent::Top => None,
    };
    let place = match under.as_deref() {
        Some(id) => Parent::Of(id),
        None => asked,
    };

    // Which project's: `?project=none` those of none, `?project=<id>` that one's.
    let project = http::query(request, "project")?;

    let filter = Filter {
        project: in_project_of(project.as_deref()),
        statuses: &statuses,
        priorities: &priorities,
        assignee: assignee_of(assignee.as_deref(), &entered.user),
        parent: place,
        label: label.as_deref(),
        words: &words,
    };

    let asked = http::page(request)?;
    let page = call
        .db
        .issues()
        .page(org, &filter, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/issues/<id or number>`: one issue.
pub async fn get(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    Ok(http::json(200, &issue)?)
}

/// `POST /v1/orgs/<org>/issues`: adds an issue, numbered the org's next, made by the member. A
/// 400 for a title that isn't one line of 1 to 255 characters, a description over 20,000, a
/// due day that isn't one, an assignee who isn't a member, labels that aren't the org's, or a
/// parent that isn't, or already as deep as a tree goes.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Added = http::body(request).await?;

    // What it says, checked: a blank description is none.
    let title = title_of(&body.title).map_err(refused)?;
    let description = match body.description.as_deref() {
        Some(text) => description_of(text).map_err(refused)?,
        None => None,
    };
    if let Some(day) = body.due_on.as_deref() {
        dated(day)?;
    }
    if let Some(member) = body.assignee_id.as_deref() {
        assignable(call, org, member).await?;
    }
    labelled(call, org, &body.label_ids).await?;
    if let Some(project) = body.project_id.as_deref() {
        in_project(call, org, project).await?;
    }
    carried(call, org, &body.idea_ids).await?;

    // Its parent, by its id, the tree checked: a new issue has nothing under it.
    let id = random::id()?;
    let parent = match body.parent_id.as_deref() {
        Some(key) => Some(nested(call, org, (&id, 0), key).await?),
        None => None,
    };

    // Where it starts: in the backlog unless given a status, stamped as that status says.
    let status = body.status.unwrap_or(Status::Backlog);
    let issue = NewIssue {
        id: &id,
        member: &entered.user,
        title,
        description,
        status,
        priority: body.priority.unwrap_or(Priority::None),
        assignee: body.assignee_id.as_deref(),
        due_on: body.due_on.as_deref(),
        labels: &body.label_ids,
        parent: parent.as_deref(),
        project: body.project_id.as_deref(),
        ideas: &body.idea_ids,
        stamps: stamped(Stamps::default(), status, call.now),
    };
    let added = call.db.issues().add(org, &issue, call.now).await?;
    Ok(http::json(201, &added)?)
}

/// `PUT /v1/orgs/<org>/issues/<id or number>`: changes what it gives of an issue; any member
/// may, as issues are the org's. A 404 for no such issue; a 400 as for adding one.
pub async fn update(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Changed = http::body(request).await?;
    let issue = found(call, org, key).await?;

    // What it says, checked: a blank description, like null, takes it off.
    let title = body
        .title
        .as_deref()
        .map(title_of)
        .transpose()
        .map_err(refused)?;
    let description = match &body.description {
        None => None,
        Some(None) => Some(None),
        Some(Some(text)) => Some(description_of(text).map_err(refused)?),
    };
    let due_on = body.due_on.as_ref().map(|day| day.as_deref());
    if let Some(Some(day)) = due_on {
        dated(day)?;
    }
    let assignee = body.assignee_id.as_ref().map(|member| member.as_deref());
    if let Some(Some(member)) = assignee {
        assignable(call, org, member).await?;
    }
    if let Some(labels) = &body.label_ids {
        labelled(call, org, labels).await?;
    }
    let project = body.project_id.as_ref().map(|project| project.as_deref());
    if let Some(Some(project)) = project {
        in_project(call, org, project).await?;
    }
    if let Some(ideas) = &body.idea_ids {
        carried(call, org, ideas).await?;
    }

    // A new parent, by its id, the tree checked with the issue's own sub-issues under it; null
    // makes it a top-level issue.
    let parent = match body.parent_id.as_ref() {
        None => None,
        Some(None) => Some(None),
        Some(Some(key)) => Some(Some(
            nested(call, org, (&issue.id, issue.number), key).await?,
        )),
    };

    // A new status, with the stamps it gives the issue from the ones it has: moved to done,
    // it is completed now; back to todo, no longer.
    let had = Stamps {
        started_at: issue.started_at,
        completed_at: issue.completed_at,
    };
    let status = body
        .status
        .map(|status| (status, stamped(had, status, call.now)));

    let change = Change {
        title,
        description,
        status,
        priority: body.priority,
        assignee,
        due_on,
        labels: body.label_ids.as_deref(),
        parent: parent.as_ref().map(|parent| parent.as_deref()),
        project,
        ideas: body.idea_ids.as_deref(),
    };
    let updated = call
        .db
        .issues()
        .update(org, &issue.id, &change, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &updated)?)
}

/// `DELETE /v1/orgs/<org>/issues/<id or number>`: removes an issue, with its labels; its number
/// is never given again.
pub async fn remove(
    org: &str,
    key: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let issue = found(call, org, key).await?;
    if !call.db.issues().remove(org, &issue.id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `org`'s issue named `key` in the path, by its number or its id; a 404 when it has none.
pub(super) async fn found(call: &Call<'_>, org: &str, key: &str) -> Result<Issue, Refusal> {
    looked_up(call, org, key)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// `org`'s issue `key`, by its number or its id; none when it has none.
async fn looked_up(call: &Call<'_>, org: &str, key: &str) -> Result<Option<Issue>, Refusal> {
    let issues = call.db.issues();
    let issue = match key_of(key) {
        Key::Number(number) => issues.numbered(org, number).await?,
        Key::Id(id) => issues.find(org, id).await?,
    };
    Ok(issue)
}

/// The id of `org`'s issue `key` (its id or its number) as a parent; a 400 when it has none.
async fn parent_id(call: &Call<'_>, org: &str, key: &str) -> Result<String, Refusal> {
    match looked_up(call, org, key).await? {
        Some(issue) => Ok(issue.id),
        None => Err(Refusal::bad_request(format!("No such issue: {key}."))),
    }
}

/// The id of the parent `key` names for the issue `(id, number)`, once the tree is checked
/// (xsocial_core::issues::tree): never under itself or one of its own sub-issues, never deeper
/// than 5 levels with its own sub-issues under it. A 400 saying why otherwise ("#9 is already
/// under #7"). A new issue, not yet stored, has none under it.
async fn nested(
    call: &Call<'_>,
    org: &str,
    (id, number): (&str, i64),
    key: &str,
) -> Result<String, Refusal> {
    let parent = parent_id(call, org, key).await?;
    let issues = call.db.issues();
    let chain = issues.chain(org, &parent).await?;
    let below = issues.below(org, id).await?;
    match nesting_problem(id, number, &chain, below) {
        Some(problem) => Err(refused(problem)),
        None => Ok(parent),
    }
}

/// Refuses (400) ideas given twice, too many, or not the org's.
async fn carried(call: &Call<'_>, org: &str, ideas: &[String]) -> Result<(), Refusal> {
    if let Some(problem) = ids_problem(ideas, "ideas", MAX_IDEAS, "an issue") {
        return Err(refused(problem));
    }
    let missing = call.db.issues().missing_ideas(org, ideas).await?;
    if let Some(idea) = missing.first() {
        return Err(Refusal::bad_request(format!("No such idea: {idea}.")));
    }
    Ok(())
}

/// Refuses (400) a project that isn't one of the org's.
async fn in_project(call: &Call<'_>, org: &str, project: &str) -> Result<(), Refusal> {
    if call.db.projects().find(org, project).await?.is_none() {
        return Err(Refusal::bad_request(format!("No such project: {project}.")));
    }
    Ok(())
}

/// Refuses (400) a day that isn't one.
pub(super) fn dated(day: &str) -> Result<(), Refusal> {
    match day_problem(day) {
        Some(problem) => Err(refused(problem)),
        None => Ok(()),
    }
}

/// Refuses (400) an assignee, or a lead, who isn't one of the org's members.
pub(super) async fn assignable(call: &Call<'_>, org: &str, member: &str) -> Result<(), Refusal> {
    if call.db.members().role(org, member).await?.is_none() {
        return Err(Refusal::bad_request(format!("No such member: {member}.")));
    }
    Ok(())
}

/// Refuses (400) labels given twice, too many, or not the org's.
async fn labelled(call: &Call<'_>, org: &str, labels: &[String]) -> Result<(), Refusal> {
    if let Some(problem) = ids_problem(labels, "labels", MAX_LABELS, "an issue") {
        return Err(refused(problem));
    }
    let missing = call.db.issue_labels().missing(org, labels).await?;
    if let Some(label) = missing.first() {
        return Err(Refusal::bad_request(format!("No such label: {label}.")));
    }
    Ok(())
}

/// A rule's problem ("an issue needs a title") as a 400 ("An issue needs a title.").
pub(super) fn refused(problem: String) -> Refusal {
    Refusal::bad_request(sentence(&problem))
}
