//! The org's projects (`projects`): larger outcomes its issues may belong to, in the lists' order
//! (by status, backlog first and canceled last, then name), each with how far its issues are.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::issues::priority::Priority;
use xsocial_core::issues::project::PROJECT_STATUSES;
pub use xsocial_core::issues::project::{Project, ProjectPage as Page, ProjectStatus};

use crate::models::{Db, changes, json, ms, optional};

pub struct Projects<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A project to add; its texts trimmed, its lead a member and its dates in order (the caller
/// checks).
pub struct NewProject<'a> {
    pub id: &'a str,
    /// The member making it.
    pub member: &'a str,
    pub name: &'a str,
    pub summary: Option<&'a str>,
    pub description: Option<&'a str>,
    pub status: ProjectStatus,
    pub priority: Priority,
    pub lead: Option<&'a str>,
    pub start_on: Option<&'a str>,
    pub target_on: Option<&'a str>,
}

/// What changes of a project: each part given, in place of what it had; `Some(None)` clears one
/// that may be none.
pub struct Change<'a> {
    pub name: Option<&'a str>,
    pub summary: Option<Option<&'a str>>,
    pub description: Option<Option<&'a str>>,
    pub status: Option<ProjectStatus>,
    pub priority: Option<Priority>,
    pub lead: Option<Option<&'a str>>,
    pub start_on: Option<Option<&'a str>>,
    pub target_on: Option<Option<&'a str>>,
}

/// A project as D1 answers it, its issues' progress as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    name: String,
    summary: Option<String>,
    description: Option<String>,
    status: ProjectStatus,
    priority: Priority,
    lead_id: Option<String>,
    start_on: Option<String>,
    target_on: Option<String>,
    issues: String,
    created_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn project(self) -> worker::Result<Project> {
        let issues = serde_json::from_str(&self.issues).map_err(|error| {
            worker::Error::RustError(format!("project {}'s issues: {error}", self.id))
        })?;
        Ok(Project {
            issues,
            id: self.id,
            name: self.name,
            summary: self.summary,
            description: self.description,
            status: self.status,
            priority: self.priority,
            lead_id: self.lead_id,
            start_on: self.start_on,
            target_on: self.target_on,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// A project's columns, as `p`, its issues' progress as JSON: done of all but the canceled,
/// `{ "done": 3, "total": 8 }`.
const PROJECT: &str = "p.id, p.name, p.summary, p.description, p.status, p.priority,
    p.lead_id AS leadId, p.start_on AS startOn, p.target_on AS targetOn,
    p.created_by AS createdBy, p.created_at AS createdAt, p.updated_at AS updatedAt,
    (SELECT json_object('done', count(CASE WHEN i.status = 'done' THEN 1 END),
                        'total', count(CASE WHEN i.status <> 'canceled' THEN 1 END))
     FROM issues AS i WHERE i.project_id = p.id) AS issues";

impl Projects<'_> {
    /// Up to `limit` of `org`'s projects of one of `statuses` (any when empty), in the lists'
    /// order ([`order_of`]), from the project `from` on (the previous page's `next`).
    pub async fn page(
        &self,
        org: &str,
        statuses: &[ProjectStatus],
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 one more than asked, ?4 the statuses (`[]` for any).
        let statuses: Vec<&str> = statuses.iter().map(|status| status.as_str()).collect();
        let statuses = json(&statuses)?;
        let order = order_of("p");
        let after = format!(
            "?2 IS NULL OR ({order}) >= (SELECT {} FROM projects AS f
                                         WHERE f.org_id = ?1 AND f.id = ?2)",
            order_of("f")
        );
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {PROJECT} FROM projects AS p
                     WHERE p.org_id = ?1
                       AND (?4 = '[]' OR p.status IN (SELECT value FROM json_each(?4)))
                       AND ({after})
                     ORDER BY {order} LIMIT ?3"
                ),
                &[
                    D1Type::Text(org),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                    D1Type::Text(&statuses),
                ],
            )?
            .all()
            .await?
            .results()?;

        // One read past the page's end: its id starts the next page.
        let mut projects = rows
            .into_iter()
            .map(Row::project)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (projects.len() > limit)
            .then(|| projects.pop().map(|project| project.id))
            .flatten();
        Ok(Page { projects, next })
    }

    /// `org`'s project `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Project>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {PROJECT} FROM projects AS p WHERE p.org_id = ?1 AND p.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::project).transpose()
    }

    /// Adds `project` to `org` at `now`; the project, or `None` when one is named so already,
    /// whatever its case.
    pub async fn add(
        &self,
        org: &str,
        project: &NewProject<'_>,
        now: i64,
    ) -> worker::Result<Option<Project>> {
        let added = self
            .db
            .statement(
                "INSERT INTO projects (id, org_id, name, summary, description, status, priority,
                                       lead_id, start_on, target_on, created_by, created_at,
                                       updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)
                 ON CONFLICT (org_id, name) DO NOTHING",
                &[
                    D1Type::Text(project.id),
                    D1Type::Text(org),
                    D1Type::Text(project.name),
                    optional(project.summary),
                    optional(project.description),
                    D1Type::Text(project.status.as_str()),
                    D1Type::Text(project.priority.as_str()),
                    optional(project.lead),
                    optional(project.start_on),
                    optional(project.target_on),
                    D1Type::Text(project.member),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&added)? == 0 {
            return Ok(None);
        }
        self.find(org, project.id).await
    }

    /// Changes what `change` gives of `org`'s project `id` at `now`. `Ok(None)` when there is no
    /// such project; `Err` from D1, as for a name another has (`UNIQUE`), which the route checks
    /// first.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        change: &Change<'_>,
        now: i64,
    ) -> worker::Result<Option<Project>> {
        // Each column given changes, the others stay; one that may become null says whether it
        // changes in a flag of its own (?4, ?6, ?10, ?12, ?14), as its new value null can't.
        let result = self
            .db
            .statement(
                "UPDATE projects SET name = coalesce(?3, name),
                                     summary = CASE WHEN ?4 THEN ?5 ELSE summary END,
                                     description = CASE WHEN ?6 THEN ?7 ELSE description END,
                                     status = coalesce(?8, status),
                                     priority = coalesce(?9, priority),
                                     lead_id = CASE WHEN ?10 THEN ?11 ELSE lead_id END,
                                     start_on = CASE WHEN ?12 THEN ?13 ELSE start_on END,
                                     target_on = CASE WHEN ?14 THEN ?15 ELSE target_on END,
                                     updated_at = ?16
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    optional(change.name),
                    D1Type::Boolean(change.summary.is_some()),
                    optional(change.summary.flatten()),
                    D1Type::Boolean(change.description.is_some()),
                    optional(change.description.flatten()),
                    optional(change.status.map(ProjectStatus::as_str)),
                    optional(change.priority.map(Priority::as_str)),
                    D1Type::Boolean(change.lead.is_some()),
                    optional(change.lead.flatten()),
                    D1Type::Boolean(change.start_on.is_some()),
                    optional(change.start_on.flatten()),
                    D1Type::Boolean(change.target_on.is_some()),
                    optional(change.target_on.flatten()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.find(org, id).await
    }

    /// Removes `org`'s project `id`, its issues staying with none; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM projects WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Whether another of `org`'s projects than `id` (none for a new one) is named `name`,
    /// whatever its case.
    pub async fn named(&self, org: &str, name: &str, id: Option<&str>) -> worker::Result<bool> {
        let found: Option<Taken> = self
            .db
            .statement(
                "SELECT count(*) AS taken FROM projects
                 WHERE org_id = ?1 AND name = ?2 AND (?3 IS NULL OR id <> ?3)",
                &[D1Type::Text(org), D1Type::Text(name), optional(id)],
            )?
            .first(None)
            .await?;
        Ok(found.is_some_and(|found| found.taken > 0))
    }

    /// Takes the lead of `org`'s projects off `user`, unless they are still one of its members;
    /// for the batch removing them (models/members.rs, `remove`), after the removal, as their
    /// issues are unassigned.
    pub(in crate::models) fn unlead_leaver(
        &self,
        org: &str,
        user: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE projects SET lead_id = NULL
             WHERE org_id = ?1 AND lead_id = ?2
               AND NOT EXISTS (SELECT 1 FROM members WHERE org_id = ?1 AND user_id = ?2)",
            &[D1Type::Text(org), D1Type::Text(user)],
        )
    }
}

/// How many projects have a name, as D1 answers it.
#[derive(Deserialize)]
struct Taken {
    taken: i64,
}

/// The lists' order of the projects as `alias`, as an SQL row of values: the status's rank
/// (backlog first, canceled last), then the name (whatever its case: the column's `NOCASE`),
/// then the id.
///
///   order_of("p") → "CASE p.status WHEN 'backlog' THEN 0 … WHEN 'canceled' THEN 4 END,
///                    p.name, p.id"
fn order_of(alias: &str) -> String {
    let arms: Vec<String> = PROJECT_STATUSES
        .iter()
        .enumerate()
        .map(|(rank, status)| format!("WHEN '{}' THEN {rank}", status.as_str()))
        .collect();
    format!(
        "CASE {alias}.status {} END, {alias}.name, {alias}.id",
        arms.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_by_status_then_name_then_id() {
        let order = order_of("p");

        assert!(order.starts_with("CASE p.status WHEN 'backlog' THEN 0 WHEN 'planned' THEN 1"));
        assert!(order.ends_with("WHEN 'canceled' THEN 4 END, p.name, p.id"));
    }
}
