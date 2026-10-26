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

/// Which issues a page keeps: all that hold, each when given.
pub struct Filter<'a> {
    /// Of one of these statuses; any when empty.
    pub statuses: &'a [Status],
    /// Of one of these priorities; any when empty.
    pub priorities: &'a [Priority],
    pub assignee: Assignee<'a>,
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
    /// From its status (`xsocial_core::issues::status::stamped`).
    pub stamps: Stamps,
}

/// What changes of an issue: each part given, in place of what it had; `Some(None)` clears one
/// that may be none (the description, the assignee, the due day).
pub struct Change<'a> {
    pub title: Option<&'a str>,
    pub description: Option<Option<&'a str>>,
    /// With the stamps it gives (`stamped`), which change with it alone.
    pub status: Option<(Status, Stamps)>,
    pub priority: Option<Priority>,
    pub assignee: Option<Option<&'a str>>,
    pub due_on: Option<Option<&'a str>>,
    pub labels: Option<&'a [String]>,
}

/// An issue as D1 answers it, its labels as JSON.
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
    created_by: String,
    started_at: Option<i64>,
    completed_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn issue(self) -> worker::Result<Issue> {
        let labels = serde_json::from_str(&self.labels).map_err(|error| {
            worker::Error::RustError(format!("issue {}'s labels: {error}", self.id))
        })?;
        Ok(Issue {
            labels,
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

/// An issue's columns, as `i`, with its labels by name as a JSON array.
const ISSUE: &str = "i.id, i.number, i.title, i.description, i.status, i.priority,
    i.assignee_id AS assigneeId, i.due_on AS dueOn, i.created_by AS createdBy,
    i.started_at AS startedAt, i.completed_at AS completedAt,
    i.created_at AS createdAt, i.updated_at AS updatedAt,
    (SELECT json_group_array(json_object('id', l.id, 'name', l.name, 'createdAt', l.created_at))
     FROM (SELECT l.id, l.name, l.created_at FROM issue_label_links AS ll
           JOIN issue_labels AS l ON l.id = ll.label_id
           WHERE ll.issue_id = i.id ORDER BY l.name COLLATE NOCASE, l.id) AS l) AS labels";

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
        // "none" or "member") and ?7 the member, ?8 the label, and ?9 on, one word each.
        let mut matching = String::from(
            "i.org_id = ?1
             AND (?4 = '[]' OR i.status IN (SELECT value FROM json_each(?4)))
             AND (?5 = '[]' OR i.priority IN (SELECT value FROM json_each(?5)))
             AND (?6 = 'any' OR (?6 = 'none' AND i.assignee_id IS NULL)
                  OR (?6 = 'member' AND i.assignee_id = ?7))
             AND (?8 IS NULL OR EXISTS (SELECT 1 FROM issue_label_links
                                        WHERE issue_id = i.id AND label_id = ?8))",
        );
        for index in 0..filter.words.len() {
            matching.push_str(&format!(
                " AND instr(lower(i.title || ' ' || coalesce(i.description, '')), ?{}) > 0",
                index + 9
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
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            D1Type::Integer((limit + 1) as i32),
            D1Type::Text(&statuses),
            D1Type::Text(&priorities),
            D1Type::Text(whose),
            optional(member),
            optional(filter.label),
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
                                 created_at, updated_at)
             VALUES (?1, ?2, (SELECT last FROM issue_numbers WHERE org_id = ?2), ?3, ?4, ?5, ?6,
                     ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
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
            ],
        )?;
        let labelled = self.label(org, issue.id, issue.labels)?;
        self.db.batch(vec![counted, added, labelled]).await?;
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
        // whether it changes in a flag of its own (?4, ?10, ?12), as its new value null can't.
        // The status and its stamps change together (?6 to ?9), or not at all.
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
                               updated_at = ?14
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
        self.db.batch(statements).await?;
        self.find(org, id).await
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
