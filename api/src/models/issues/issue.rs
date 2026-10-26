//! The org's issues (`issues`, with their `issue_label_links` and the org's `issue_numbers`):
//! its pieces of work, in the lists' order (by status, then priority, then newest first).
//!
//! An issue added takes the org's next number: its counter in `issue_numbers` goes up by one in
//! the same batch, so two issues added at once never share one, and a number is never given
//! twice, even once its issue is removed.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
pub use xsocial_core::issues::issue::{Issue, IssuePage as Page};
use xsocial_core::issues::priority::{PRIORITIES, Priority};
use xsocial_core::issues::status::{STATUSES, Stamps, Status};
use xsocial_core::issues::tree::{Above, MAX_DEPTH};

use crate::models::{Db, changes, json, ms, optional};

pub struct Issues<'a> {
    pub(in crate::models) db: &'a Db,
}

/// Whose issues a page keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assignee<'a> {
    /// Anyone's, and no one's.
    Any,
    /// Only those no one has.
    Nobody,
    /// Only this member's.
    Member(&'a str),
}

/// Where in the tree of issues a page keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parent<'a> {
    /// Anywhere: top-level issues and sub-issues alike.
    Any,
    /// Only the top-level ones, under no issue.
    Top,
    /// Only the sub-issues right under this issue (its id).
    Of(&'a str),
}

/// Which project's issues a page keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InProject<'a> {
    /// Any project's, and those of none.
    Any,
    /// Only those that belong to no project.
    None,
    /// Only this project's (its id).
    Of(&'a str),
}

/// Which issues a page keeps: all that hold, each when given.
pub struct Filter<'a> {
    pub project: InProject<'a>,
    /// Of one of these statuses; any when empty.
    pub statuses: &'a [Status],
    /// Of one of these priorities; any when empty.
    pub priorities: &'a [Priority],
    pub assignee: Assignee<'a>,
    pub parent: Parent<'a>,
    /// With this label.
    pub label: Option<&'a str>,
    /// Holding every one of these words (lower-cased) in its title or description.
    pub words: &'a [String],
}

/// An issue to add.
pub struct NewIssue<'a> {
    pub id: &'a str,
    /// The member making it.
    pub member: &'a str,
    /// Trimmed already, as is the description.
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub status: Status,
    pub priority: Priority,
    /// A member of the org, and the org's labels, each once (the caller checks).
    pub assignee: Option<&'a str>,
    pub due_on: Option<&'a str>,
    pub labels: &'a [String],
    /// The issue it is a step of (its id): the org's, the tree checked (the caller checks).
    pub parent: Option<&'a str>,
    /// The project it belongs to (its id): the org's (the caller checks).
    pub project: Option<&'a str>,
    /// The ideas it carries out: the org's, each once (the caller checks).
    pub ideas: &'a [String],
    /// From its status (`xsocial_core::issues::status::stamped`).
    pub stamps: Stamps,
}

/// What changes of an issue: each part given, in place of what it had; `Some(None)` clears one
/// that may be none (the description, the assignee, the due day, the parent).
pub struct Change<'a> {
    pub title: Option<&'a str>,
    pub description: Option<Option<&'a str>>,
    /// With the stamps it gives (`stamped`), which change with it alone.
    pub status: Option<(Status, Stamps)>,
    pub priority: Option<Priority>,
    pub assignee: Option<Option<&'a str>>,
    pub due_on: Option<Option<&'a str>>,
    pub labels: Option<&'a [String]>,
    pub parent: Option<Option<&'a str>>,
    pub project: Option<Option<&'a str>>,
    /// All the ideas it carries out from now on; those it had and keeps stay linked as they were.
    pub ideas: Option<&'a [String]>,
}

/// An issue as D1 answers it, its labels, its parent and its sub-issues' progress as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    number: i64,
    title: String,
    description: Option<String>,
    status: Status,
    priority: Priority,
    assignee_id: Option<String>,
    due_on: Option<String>,
    labels: String,
    parent: Option<String>,
    project: Option<String>,
    ideas: String,
    sub_issues: String,
    created_by: String,
    started_at: Option<i64>,
    completed_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn issue(self) -> worker::Result<Issue> {
        let read = |what: &str, error: serde_json::Error| {
            worker::Error::RustError(format!("issue {}'s {what}: {error}", self.id))
        };
        let labels = serde_json::from_str(&self.labels).map_err(|error| read("labels", error))?;
        let parent = self
            .parent
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| read("parent", error))?;
        let project = self
            .project
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| read("project", error))?;
        let ideas = serde_json::from_str(&self.ideas).map_err(|error| read("ideas", error))?;
        let sub_issues =
            serde_json::from_str(&self.sub_issues).map_err(|error| read("sub-issues", error))?;
        Ok(Issue {
            labels,
            parent,
            project,
            ideas,
            sub_issues,
            id: self.id,
            number: self.number,
            title: self.title,
            description: self.description,
            status: self.status,
            priority: self.priority,
            assignee_id: self.assignee_id,
            due_on: self.due_on,
            created_by: self.created_by,
            started_at: self.started_at,
            completed_at: self.completed_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// An issue's columns, as `i`, each as JSON: its labels by name and its ideas, oldest linked
/// first, arrays; its parent and its project, objects (null for none); and its sub-issues'
/// progress, done of all but the canceled: `{ "done": 1, "total": 3 }`. An idea's title is its
/// text's first line, its heading's, quote's and list's marks taken off, at most 120 characters:
/// "## Why we hire slowly\n- …" → "Why we hire slowly".
const ISSUE: &str = "i.id, i.number, i.title, i.description, i.status, i.priority,
    i.assignee_id AS assigneeId, i.due_on AS dueOn, i.created_by AS createdBy,
    i.started_at AS startedAt, i.completed_at AS completedAt,
    i.created_at AS createdAt, i.updated_at AS updatedAt,
    (SELECT json_group_array(json_object('id', l.id, 'name', l.name, 'createdAt', l.created_at))
     FROM (SELECT l.id, l.name, l.created_at FROM issue_label_links AS ll
           JOIN issue_labels AS l ON l.id = ll.label_id
           WHERE ll.issue_id = i.id ORDER BY l.name COLLATE NOCASE, l.id) AS l) AS labels,
    (SELECT json_object('id', p.id, 'number', p.number, 'title', p.title, 'status', p.status)
     FROM issues AS p WHERE p.id = i.parent_id) AS parent,
    (SELECT json_object('id', j.id, 'name', j.name, 'status', j.status)
     FROM projects AS j WHERE j.id = i.project_id) AS project,
    (SELECT json_group_array(json_object('id', d.id, 'title', d.title))
     FROM (SELECT d.id, substr(trim(ltrim(substr(d.body, 1, instr(d.body || char(10), char(10)) - 1),
                                          '#>-*[] ')), 1, 120) AS title
           FROM issue_ideas AS l JOIN ideas AS d ON d.id = l.idea_id
           WHERE l.issue_id = i.id ORDER BY l.created_at, d.id) AS d) AS ideas,
    (SELECT json_object('done', count(CASE WHEN s.status = 'done' THEN 1 END),
                        'total', count(CASE WHEN s.status <> 'canceled' THEN 1 END))
     FROM issues AS s WHERE s.parent_id = i.id) AS subIssues";

impl Issues<'_> {
    /// Up to `limit` of `org`'s issues that `filter` keeps, in the lists' order ([`order_of`]),
    /// from the issue `from` on (the previous page's `next`; the first page when `None`). A
    /// `from` that isn't one of the org's issues gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        filter: &Filter<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // What the issues are kept to, each part true when its filter isn't given: ?1 the org,
        // ?4 the statuses and ?5 the priorities (JSON arrays, `[]` for any), ?6 whose ("any",
        // "none" or "member") and ?7 the member, ?8 the label, ?9 where in the tree ("any",
        // "top" or "of") and ?10 the parent, ?11 which project's ("any", "none" or "of") and ?12
        // the project, and ?13 on, one word each.
        let mut matching = String::from(
            "i.org_id = ?1
             AND (?4 = '[]' OR i.status IN (SELECT value FROM json_each(?4)))
             AND (?5 = '[]' OR i.priority IN (SELECT value FROM json_each(?5)))
             AND (?6 = 'any' OR (?6 = 'none' AND i.assignee_id IS NULL)
                  OR (?6 = 'member' AND i.assignee_id = ?7))
             AND (?8 IS NULL OR EXISTS (SELECT 1 FROM issue_label_links
                                        WHERE issue_id = i.id AND label_id = ?8))
             AND (?9 = 'any' OR (?9 = 'top' AND i.parent_id IS NULL)
                  OR (?9 = 'of' AND i.parent_id = ?10))
             AND (?11 = 'any' OR (?11 = 'none' AND i.project_id IS NULL)
                  OR (?11 = 'of' AND i.project_id = ?12))",
        );
        for index in 0..filter.words.len() {
            matching.push_str(&format!(
                " AND instr(lower(i.title || ' ' || coalesce(i.description, '')), ?{}) > 0",
                index + 13
            ));
        }

        // The values, in the placeholders' order; ?3 one more than asked, to know whether a
        // next page starts after it.
        let statuses: Vec<&str> = filter.statuses.iter().map(|s| s.as_str()).collect();
        let priorities: Vec<&str> = filter.priorities.iter().map(|p| p.as_str()).collect();
        let statuses = json(&statuses)?;
        let priorities = json(&priorities)?;
        let (whose, member) = match filter.assignee {
            Assignee::Any => ("any", None),
            Assignee::Nobody => ("none", None),
            Assignee::Member(member) => ("member", Some(member)),
        };
        let (place, parent) = match filter.parent {
            Parent::Any => ("any", None),
            Parent::Top => ("top", None),
            Parent::Of(parent) => ("of", Some(parent)),
        };
        let (whose_project, project) = match filter.project {
            InProject::Any => ("any", None),
            InProject::None => ("none", None),
            InProject::Of(project) => ("of", Some(project)),
        };
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            D1Type::Integer((limit + 1) as i32),
            D1Type::Text(&statuses),
            D1Type::Text(&priorities),
            D1Type::Text(whose),
            optional(member),
            optional(filter.label),
            D1Type::Text(place),
            optional(parent),
            D1Type::Text(whose_project),
            optional(project),
        ];
        values.extend(filter.words.iter().map(|word| D1Type::Text(word)));

        // The page: from the cursor's issue on, in the lists' order, compared as a whole key so
        // issues of one status, priority and time still page by id.
        let order = order_of("i");
        let after = format!(
            "?2 IS NULL OR ({order}) >= (SELECT {} FROM issues AS f WHERE f.org_id = ?1 AND f.id = ?2)",
            order_of("f")
        );
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ISSUE} FROM issues AS i WHERE {matching} AND ({after})
                     ORDER BY {order} LIMIT ?3"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;

        // One read past the page's end: its id starts the next page.
        let mut issues = rows
            .into_iter()
            .map(Row::issue)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (issues.len() > limit)
            .then(|| issues.pop().map(|issue| issue.id))
            .flatten();
        Ok(Page { issues, next })
    }

    /// `org`'s issue `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Issue>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {ISSUE} FROM issues AS i WHERE i.org_id = ?1 AND i.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::issue).transpose()
    }

    /// `org`'s issue numbered `number` (`#42` → 42), if it has one.
    pub async fn numbered(&self, org: &str, number: i64) -> worker::Result<Option<Issue>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {ISSUE} FROM issues AS i WHERE i.org_id = ?1 AND i.number = ?2"),
                &[D1Type::Text(org), D1Type::Real(number as f64)],
            )?
            .first(None)
            .await?;
        row.map(Row::issue).transpose()
    }

    /// Adds `issue` to `org` at `now`, numbered the org's next, with its labels, in one batch;
    /// the issue.
    pub async fn add(&self, org: &str, issue: &NewIssue<'_>, now: i64) -> worker::Result<Issue> {
        // The org's counter, one up (1 for its first issue), read by the insert after it.
        let counted = self.db.statement(
            "INSERT INTO issue_numbers (org_id, last) VALUES (?1, 1)
             ON CONFLICT (org_id) DO UPDATE SET last = last + 1",
            &[D1Type::Text(org)],
        )?;
        let added = self.db.statement(
            "INSERT INTO issues (id, org_id, number, title, description, status, priority,
                                 assignee_id, due_on, created_by, started_at, completed_at,
                                 created_at, updated_at, parent_id, project_id)
             VALUES (?1, ?2, (SELECT last FROM issue_numbers WHERE org_id = ?2), ?3, ?4, ?5, ?6,
                     ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13, ?14)",
            &[
                D1Type::Text(issue.id),
                D1Type::Text(org),
                D1Type::Text(issue.title),
                optional(issue.description),
                D1Type::Text(issue.status.as_str()),
                D1Type::Text(issue.priority.as_str()),
                optional(issue.assignee),
                optional(issue.due_on),
                D1Type::Text(issue.member),
                stamp(issue.stamps.started_at),
                stamp(issue.stamps.completed_at),
                ms(now),
                optional(issue.parent),
                optional(issue.project),
            ],
        )?;
        let labelled = self.label(org, issue.id, issue.labels)?;
        let linked = self.link_ideas(org, issue.id, issue.ideas, now)?;
        self.db
            .batch(vec![counted, added, labelled, linked])
            .await?;
        self.find(org, issue.id).await?.ok_or_else(|| {
            worker::Error::RustError(format!("issue {} was added but is not there", issue.id))
        })
    }

    /// Changes what `change` gives of `org`'s issue `id` at `now`, in one batch; the issue, or
    /// `None` when there is no such issue.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        change: &Change<'_>,
        now: i64,
    ) -> worker::Result<Option<Issue>> {
        if self.find(org, id).await?.is_none() {
            return Ok(None);
        }

        // Each column given changes, the others stay. A column that may become null says
        // whether it changes in a flag of its own (?4, ?10, ?12, ?15, ?17), as its new value
        // null can't. The status and its stamps change together (?6 to ?8), or not at all.
        let status = change.status.map(|(status, _)| status.as_str());
        let stamps = change.status.map(|(_, stamps)| stamps);
        let mut statements = vec![self.db.statement(
            "UPDATE issues SET title = coalesce(?3, title),
                               description = CASE WHEN ?4 THEN ?5 ELSE description END,
                               status = coalesce(?6, status),
                               started_at = CASE WHEN ?6 IS NULL THEN started_at ELSE ?7 END,
                               completed_at = CASE WHEN ?6 IS NULL THEN completed_at ELSE ?8 END,
                               priority = coalesce(?9, priority),
                               assignee_id = CASE WHEN ?10 THEN ?11 ELSE assignee_id END,
                               due_on = CASE WHEN ?12 THEN ?13 ELSE due_on END,
                               updated_at = ?14,
                               parent_id = CASE WHEN ?15 THEN ?16 ELSE parent_id END,
                               project_id = CASE WHEN ?17 THEN ?18 ELSE project_id END
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                optional(change.title),
                D1Type::Boolean(change.description.is_some()),
                optional(change.description.flatten()),
                optional(status),
                stamp(stamps.and_then(|stamps| stamps.started_at)),
                stamp(stamps.and_then(|stamps| stamps.completed_at)),
                optional(change.priority.map(Priority::as_str)),
                D1Type::Boolean(change.assignee.is_some()),
                optional(change.assignee.flatten()),
                D1Type::Boolean(change.due_on.is_some()),
                optional(change.due_on.flatten()),
                ms(now),
                D1Type::Boolean(change.parent.is_some()),
                optional(change.parent.flatten()),
                D1Type::Boolean(change.project.is_some()),
                optional(change.project.flatten()),
            ],
        )?];

        // Its labels, when given: all taken off, then the new ones put on.
        if let Some(labels) = change.labels {
            statements.push(self.db.statement(
                "DELETE FROM issue_label_links WHERE org_id = ?1 AND issue_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.label(org, id, labels)?);
        }

        // Its ideas, when given: those it no longer has unlinked, the new ones linked now, the
        // ones it keeps as they were (linked when they were, so they keep their order).
        if let Some(ideas) = change.ideas {
            statements.push(self.db.statement(
                "DELETE FROM issue_ideas
                 WHERE org_id = ?1 AND issue_id = ?2
                   AND idea_id NOT IN (SELECT value FROM json_each(?3))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(ideas)?),
                ],
            )?);
            statements.push(self.link_ideas(org, id, ideas, now)?);
        }
        self.db.batch(statements).await?;
        self.find(org, id).await
    }

    /// Those of `ids` that are none of `org`'s ideas, in the order given; none when all are.
    pub async fn missing_ideas(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        let known: Vec<Known> = self
            .db
            .statement(
                "SELECT id FROM ideas
                 WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter(|id| !known.iter().any(|known| known.id == **id))
            .cloned()
            .collect())
    }

    /// Links `org`'s issue `issue` to the ideas `ideas` it isn't linked to yet, at `now`; for the
    /// caller's batch.
    fn link_ideas(
        &self,
        org: &str,
        issue: &str,
        ideas: &[String],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT OR IGNORE INTO issue_ideas (org_id, issue_id, idea_id, created_at)
             SELECT ?1, ?2, value, ?4 FROM json_each(?3)",
            &[
                D1Type::Text(org),
                D1Type::Text(issue),
                D1Type::Text(&json(ideas)?),
                ms(now),
            ],
        )
    }

    /// Removes `org`'s issue `id`, with its labels; whether there was one. Its number stays
    /// taken.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM issues WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// The chain above `org`'s issue `parent`: the parent first, then its parent, up to a
    /// top-level issue; none when the org has no such issue. Read [`DEEPEST`] levels at most, so
    /// even a loop (which the routes never make) ends.
    ///
    ///   #9 under #8 under #1 → [#9, #8, #1]
    pub async fn chain(&self, org: &str, parent: &str) -> worker::Result<Vec<Above>> {
        let rows: Vec<Link> = self
            .db
            .statement(
                "WITH RECURSIVE up (id, number, parent_id, level) AS (
                     SELECT id, number, parent_id, 0 FROM issues WHERE org_id = ?1 AND id = ?2
                     UNION ALL
                     SELECT i.id, i.number, i.parent_id, up.level + 1
                     FROM issues AS i JOIN up ON i.id = up.parent_id
                     WHERE i.org_id = ?1 AND up.level < ?3
                 )
                 SELECT id, number FROM up ORDER BY level",
                &[
                    D1Type::Text(org),
                    D1Type::Text(parent),
                    D1Type::Integer(DEEPEST),
                ],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|link| Above {
                id: link.id,
                number: link.number,
            })
            .collect())
    }

    /// How many levels of sub-issues `org`'s issue `id` has under it: 0 for none, 1 for
    /// sub-issues alone, 2 when one of them has its own…; read [`DEEPEST`] levels at most.
    ///
    ///   #7 › #8 › #9 → 2 for #7, 1 for #8, 0 for #9
    pub async fn below(&self, org: &str, id: &str) -> worker::Result<usize> {
        let depth: Option<Depth> = self
            .db
            .statement(
                "WITH RECURSIVE down (id, level) AS (
                     SELECT id, 0 FROM issues WHERE org_id = ?1 AND id = ?2
                     UNION ALL
                     SELECT i.id, down.level + 1
                     FROM issues AS i JOIN down ON i.parent_id = down.id
                     WHERE i.org_id = ?1 AND down.level < ?3
                 )
                 SELECT coalesce(max(level), 0) AS below FROM down",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Integer(DEEPEST),
                ],
            )?
            .first(None)
            .await?;
        Ok(depth.map_or(0, |depth| depth.below))
    }

    /// Unassigns the issues `user` has in `org`, unless they are still one of its members; for
    /// the batch removing them (models/members.rs, `remove`), after the removal, so a removal
    /// refused (the last admin) unassigns nothing.
    pub(in crate::models) fn unassign_leaver(
        &self,
        org: &str,
        user: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE issues SET assignee_id = NULL
             WHERE org_id = ?1 AND assignee_id = ?2
               AND NOT EXISTS (SELECT 1 FROM members WHERE org_id = ?1 AND user_id = ?2)",
            &[D1Type::Text(org), D1Type::Text(user)],
        )
    }

    /// Gives `org`'s issue `issue` the labels `labels`; for the caller's batch.
    fn label(
        &self,
        org: &str,
        issue: &str,
        labels: &[String],
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO issue_label_links (org_id, issue_id, label_id)
             SELECT ?1, ?2, value FROM json_each(?3)",
            &[
                D1Type::Text(org),
                D1Type::Text(issue),
                D1Type::Text(&json(labels)?),
            ],
        )
    }
}

/// How many levels the tree's queries read at most: twice the deepest a tree goes
/// (`xsocial_core::issues::tree::MAX_DEPTH`), to see past it, and still end on a loop.
const DEEPEST: i32 = 2 * MAX_DEPTH as i32;

/// An issue of a chain, as D1 answers it.
#[derive(Deserialize)]
struct Link {
    id: String,
    number: i64,
}

/// An idea's id, as D1 answers it.
#[derive(Deserialize)]
struct Known {
    id: String,
}

/// How deep the sub-issues under an issue go, as D1 answers it.
#[derive(Deserialize)]
struct Depth {
    below: usize,
}

/// A time that may be missing, as D1 takes it: the milliseconds, or null.
fn stamp(value: Option<i64>) -> D1Type<'static> {
    value.map_or(D1Type::Null, ms)
}

/// The lists' order of the issues as `alias`, as an SQL row of values to sort and compare by:
/// the status's rank (backlog first, canceled last), the priority's (urgent first, none last),
/// the newest first (the time negated), then the id, so no two issues tie.
///
///   order_of("i") → "CASE i.status WHEN 'backlog' THEN 0 … WHEN 'canceled' THEN 5 END,
///                    CASE i.priority WHEN 'urgent' THEN 0 … WHEN 'none' THEN 4 END,
///                    -i.created_at, i.id"
fn order_of(alias: &str) -> String {
    let status = rank_of(&format!("{alias}.status"), STATUSES.map(Status::as_str));
    let priority = rank_of(
        &format!("{alias}.priority"),
        PRIORITIES.map(Priority::as_str),
    );
    format!("{status}, {priority}, -{alias}.created_at, {alias}.id")
}

/// An SQL `CASE` giving `column`'s text its place among `texts`, from 0.
///
///   rank_of("i.priority", ["urgent", "none"]) → "CASE i.priority WHEN 'urgent' THEN 0
///                                                WHEN 'none' THEN 1 END"
fn rank_of<const N: usize>(column: &str, texts: [&str; N]) -> String {
    let arms: Vec<String> = texts
        .iter()
        .enumerate()
        .map(|(rank, text)| format!("WHEN '{text}' THEN {rank}"))
        .collect();
    format!("CASE {column} {} END", arms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_a_column_by_its_texts_order() {
        assert_eq!(
            rank_of("i.priority", ["urgent", "none"]),
            "CASE i.priority WHEN 'urgent' THEN 0 WHEN 'none' THEN 1 END"
        );
    }

    #[test]
    fn orders_by_status_then_priority_then_newest_then_id() {
        let order = order_of("f");

        assert!(order.starts_with("CASE f.status WHEN 'backlog' THEN 0 WHEN 'todo' THEN 1"));
        assert!(order.contains("WHEN 'canceled' THEN 5 END, CASE f.priority WHEN 'urgent' THEN 0"));
        assert!(order.ends_with("WHEN 'none' THEN 4 END, -f.created_at, f.id"));
    }
}
