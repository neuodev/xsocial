//! The people an org monitors, one per LinkedIn profile, each owned by a member (docs/cloud.md,
//! §2). Never deleted: removing one sets `removed_at`, and adding it again brings it back with its
//! history. Archiving one sets `archived_at`: off the list and out of runs, listed apart until
//! unarchived; adding it again keeps it archived. See migrations/0002_leads.sql and
//! 0034_archive.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::ids::{LeadId, OrgId};
use xsocial_core::stages::stage::Stage;

use super::{Db, changes, json, ms, optional};

pub struct Leads<'a> {
    pub(super) db: &'a Db,
}

/// How one of a member's leads stands, for the analytics of the list since a moment: when it
/// was added and removed, and whether since then it posted or commented, the member engaged with
/// it, commented on its activity, and it answered one of those comments. As the desktop's
/// `models::leads::Standing`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub added_at: i64,
    pub removed_at: Option<i64>,
    pub active: bool,
    pub engaged: bool,
    pub commented: bool,
    pub responded: bool,
}

impl Leads<'_> {
    /// How each of `owner`'s leads in `org` stands since `since`, removed ones too, oldest first
    /// (see [`Standing`]). The lead answered a comment when the response's profile is the lead's,
    /// or, with none linked, its name is.
    pub async fn standings(
        &self,
        org: &str,
        owner: &str,
        since: i64,
    ) -> worker::Result<Vec<Standing>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            added_at: i64,
            removed_at: Option<i64>,
            active: i64,
            engaged: i64,
            commented: i64,
            responded: i64,
        }
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT leads.created_at AS addedAt, leads.removed_at AS removedAt,
                     EXISTS (SELECT 1 FROM activities
                             WHERE activities.lead_id = leads.id
                               AND activities.kind IN ('post', 'comment')
                               AND coalesce(activities.occurred_at, activities.created_at) >= ?3
                     ) AS active,
                     EXISTS (SELECT 1 FROM engagements
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.made_at >= ?3
                               AND engagements.undone_at IS NULL
                     ) AS engaged,
                     EXISTS (SELECT 1 FROM engagements
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.part = 'comment'
                               AND engagements.made_at >= ?3
                     ) AS commented,
                     EXISTS (SELECT 1 FROM responses
                             JOIN engagements ON engagements.id = responses.engagement_id
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.part = 'comment'
                               AND engagements.made_at >= ?3
                               AND (responses.by_url = leads.linkedin_url
                                    OR (responses.by_url IS NULL
                                        AND responses.by_name = leads.name))
                     ) AS responded
                 FROM leads
                 WHERE leads.org_id = ?1 AND leads.owner_id = ?2
                 ORDER BY leads.created_at, leads.id",
                &[D1Type::Text(org), D1Type::Text(owner), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| Standing {
                added_at: row.added_at,
                removed_at: row.removed_at,
                active: row.active == 1,
                engaged: row.engaged == 1,
                commented: row.commented == 1,
                responded: row.responded == 1,
            })
            .collect())
    }
}

/// A lead, as the desktop's `Lead` (desktop/src-tauri/src/models/leads.rs), with its owner.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub id: String,
    /// The member whose lead it is.
    pub owner_id: String,
    /// Always canonical (packages/core, leads::canonical_url).
    pub linkedin_url: String,
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
    pub location: Option<String>,
    pub created_at: i64,
    pub removed_at: Option<i64>,
    /// When its owner put it aside: off the list, out of runs and the review; `None` while on it.
    pub archived_at: Option<i64>,
    /// The org's lead tags it has (models/tagging), in no order.
    #[serde(default, deserialize_with = "super::text_list")]
    pub tag_ids: Vec<String>,
    /// The org's company tags on the companies it works at (models/employees.rs), each once, in
    /// no order: what the desktop's Leads screen filters by company tag. A lead at Neuodev
    /// (Hiring, Customer) and Acme (Hiring) has Hiring and Customer.
    #[serde(default, deserialize_with = "super::text_list")]
    pub company_tag_ids: Vec<String>,
    /// Its stage in the cycle from the first comment to a customer (models/stages/stage.rs);
    /// `None` until first decided.
    #[serde(default)]
    pub stage: Option<Stage>,
}

/// A lead's id, found by its canonical profile ([`Leads::find_lead_ids_by_url`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadIdByUrl {
    pub lead_id: LeadId,
    pub linkedin_url: String,
}

/// What the page a lead was added from shows of them: its canonical profile, and the rest each
/// trimmed, a blank one as none (the caller cleans them).
#[derive(Debug, Serialize)]
pub struct Details {
    pub url: String,
    pub name: Option<String>,
    pub headline: Option<String>,
    pub location: Option<String>,
    pub picture_url: Option<String>,
}

/// One page of an org's leads, oldest first: `total` matching across every page, and the lead
/// the next page starts at, `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub leads: Vec<Lead>,
    pub total: i64,
    pub next: Option<String>,
}

/// The columns of a [`Lead`], as its fields are named; its own tags and its companies' tags each
/// as a JSON list, `'["t1","t2"]'`, `'[]'` for none, a company tag listed once however many of
/// its companies have it; and its stage, null until first decided.
const LEAD: &str = "id, owner_id AS ownerId, linkedin_url AS linkedinUrl, name,
                    picture_url AS pictureUrl, headline, location, created_at AS createdAt,
                    removed_at AS removedAt, archived_at AS archivedAt,
                    (SELECT json_group_array(tag_id) FROM lead_tag_links
                     WHERE lead_tag_links.lead_id = leads.id) AS tagIds,
                    (SELECT json_group_array(DISTINCT company_tag_links.tag_id) FROM employees
                     JOIN company_tag_links ON company_tag_links.company_id = employees.company_id
                     WHERE employees.lead_id = leads.id) AS companyTagIds,
                    (SELECT stages.stage FROM stages
                     WHERE stages.org_id = leads.org_id AND stages.lead_id = leads.id) AS stage";

/// What a page of an org's leads holds ([`Leads::list_leads`]).
pub struct LeadQuery<'a> {
    /// The archived leads, or (`false`) those on the list.
    pub archived: bool,
    /// The words every lead holds in its name, headline, location or profile link, lower-cased;
    /// none for every lead.
    pub words: &'a [String],
    /// The stages a lead is in, any of them; none for every lead, those never decided too.
    pub stages: &'a [Stage],
    /// The lead the page starts at (the previous page's `next`); `None` for the first page.
    pub from: Option<&'a str>,
    /// The most leads the page holds.
    pub limit: usize,
}

/// The most words a search matches on, so its statement stays within D1's 100 bound values.
pub const MAX_WORDS: usize = 20;

#[derive(Deserialize)]
struct Count {
    total: i64,
}

impl Leads<'_> {
    /// Every one of `org`'s leads on the list, oldest first, none archived: what the desktop
    /// searches, ranks and counts itself (its search.rs and priority.rs), in one read rather than
    /// page by page.
    pub async fn all(&self, org: &str) -> worker::Result<Vec<Lead>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads
                     WHERE org_id = ?1 AND removed_at IS NULL AND archived_at IS NULL
                     ORDER BY created_at, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Lists a page of `org`'s leads as `query` asks, oldest first: up to its `limit` from its
    /// `from` on, archived or on the list, holding every one of its words, in one of its stages.
    /// For example, `{ archived: false, words: ["cto"], stages: [warm], from: None, limit: 50 }`
    /// → the first 50 warm leads on the list with "cto" in their headline.
    ///
    /// A `from` that isn't one of the org's leads (removed, or another org's) gives an empty page.
    pub async fn list_leads(&self, org: &str, query: &LeadQuery<'_>) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4 the stages as a JSON list (null for
        // any), ?5… the words. Which side of the archive is read is no value bound: it picks one
        // of two fixed conditions.
        let archive_condition = if query.archived {
            "archived_at IS NOT NULL"
        } else {
            "archived_at IS NULL"
        };
        let mut matching_conditions = format!(
            "org_id = ?1 AND removed_at IS NULL AND {archive_condition}
             AND (?4 IS NULL OR (SELECT stages.stage FROM stages
                                 WHERE stages.org_id = leads.org_id
                                   AND stages.lead_id = leads.id)
                                IN (SELECT value FROM json_each(?4)))"
        );
        for word_index in 0..query.words.len() {
            matching_conditions.push_str(&format!(
                " AND instr(lower(coalesce(name, '') || ' ' || coalesce(headline, '') || ' ' ||
                                 coalesce(location, '') || ' ' || linkedin_url), ?{}) > 0",
                word_index + 5
            ));
        }
        let stage_list = if query.stages.is_empty() {
            None
        } else {
            Some(json(query.stages)?)
        };
        let mut bound_values = vec![
            D1Type::Text(org),
            optional(query.from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((query.limit + 1) as i32),
            optional(stage_list.as_deref()),
        ];
        bound_values.extend(query.words.iter().map(|word| D1Type::Text(word)));

        let from_cursor_condition = "?2 IS NULL OR (created_at, id) >= (SELECT created_at, id
                                     FROM leads
                                     WHERE id = ?2 AND org_id = ?1 AND removed_at IS NULL)";
        let page_statement = self.db.statement(
            &format!(
                "SELECT {LEAD} FROM leads
                 WHERE {matching_conditions} AND ({from_cursor_condition})
                 ORDER BY created_at, id LIMIT ?3"
            ),
            &bound_values,
        )?;
        // ?2 and ?3 unused here, but bound alike, so the stages and words keep their numbers.
        let count_statement = self.db.statement(
            &format!(
                "SELECT count(*) AS total FROM leads
                 WHERE {matching_conditions} AND ?2 IS ?2 AND ?3 IS ?3"
            ),
            &bound_values,
        )?;
        // The page and the count read in one batch: one round trip, not two.
        let batch_results = self
            .db
            .batch_results(vec![page_statement, count_statement])
            .await?;
        let [page_result, count_result] =
            <[D1Result; 2]>::try_from(batch_results).map_err(|batch_results| {
                worker::Error::RustError(format!("a batch of 2 answered {}", batch_results.len()))
            })?;
        let mut page_leads: Vec<Lead> = page_result.results()?;
        let next_lead_id = (page_leads.len() > query.limit)
            .then(|| page_leads.pop().map(|lead| lead.id))
            .flatten();
        let total_count = count_result
            .results::<Count>()?
            .first()
            .map_or(0, |count| count.total);
        Ok(Page {
            leads: page_leads,
            total: total_count,
            next: next_lead_id,
        })
    }

    /// `org`'s lead `id`, on the list or removed.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Lead>> {
        self.db
            .statement(
                &format!("SELECT {LEAD} FROM leads WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// `org`'s lead with the canonical profile `url`, on the list or archived; none once removed.
    pub async fn find(&self, org: &str, url: &str) -> worker::Result<Option<Lead>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads
                     WHERE org_id = ?1 AND linkedin_url = ?2 AND removed_at IS NULL"
                ),
                &[D1Type::Text(org), D1Type::Text(url)],
            )?
            .first(None)
            .await
    }

    /// Lists every org with a lead on the list or archived, each once: the orgs the cron sweeps
    /// the stages of (stages/refresh.rs, `sweep_org_stages`).
    pub async fn list_org_ids_with_leads(&self) -> worker::Result<Vec<OrgId>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OrgRow {
            org_id: OrgId,
        }
        let org_rows: Vec<OrgRow> = self
            .db
            .statement(
                "SELECT DISTINCT org_id AS orgId FROM leads WHERE removed_at IS NULL",
                &[],
            )?
            .all()
            .await?
            .results()?;
        Ok(org_rows.into_iter().map(|org_row| org_row.org_id).collect())
    }

    /// Finds `org`'s leads, on the list or archived, whose canonical profile is one of `urls`,
    /// in one query however many there are; a profile no lead has is left out. For example,
    /// `[…/in/sara-ali, …/in/someone-else]` → `[(sara's id, …/in/sara-ali)]`.
    pub async fn find_lead_ids_by_url(
        &self,
        org: &OrgId,
        urls: &[String],
    ) -> worker::Result<Vec<LeadIdByUrl>> {
        let url_list = json(urls)?;
        self.db
            .statement(
                "SELECT id AS leadId, linkedin_url AS linkedinUrl FROM leads
                 WHERE org_id = ?1 AND removed_at IS NULL
                   AND linkedin_url IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org.as_str()), D1Type::Text(&url_list)],
            )?
            .all()
            .await?
            .results()
    }

    /// Adds the canonical profiles of `new` to `org`'s leads, owned by `owner`, at `now`, in one
    /// statement however many there are, and answers them in the order given. One already on the
    /// list stays as it is, its owner too, archived or not; one removed comes back with its
    /// history, unarchived.
    ///
    /// | before                 | after adding it again  |
    /// | ---------------------- | ---------------------- |
    /// | on the list            | on the list, unchanged |
    /// | archived               | archived, unchanged    |
    /// | removed (and archived) | on the list            |
    pub async fn add_all(
        &self,
        org: &str,
        owner: &str,
        new: &[NewLead],
        now: i64,
    ) -> worker::Result<Vec<Lead>> {
        let rows = json(new)?;
        // "WHERE true" lets SQLite tell the upsert's ON CONFLICT from a join's ON. Every SET
        // reads the row as it was, so `archived_at` is cleared only for one that was removed.
        let added: Vec<Lead> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO leads (id, org_id, owner_id, linkedin_url, created_at, updated_at)
                     SELECT value ->> 'id', ?1, ?2, value ->> 'url', ?3, ?3
                     FROM json_each(?4) WHERE true
                     ON CONFLICT (org_id, linkedin_url) DO UPDATE
                         SET removed_at = NULL,
                             archived_at = CASE WHEN removed_at IS NULL THEN archived_at END,
                             updated_at = CASE WHEN removed_at IS NULL THEN updated_at ELSE ?3 END
                     RETURNING {LEAD}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(owner),
                    ms(now),
                    D1Type::Text(&rows),
                ],
            )?
            .all()
            .await?
            .results()?;
        // RETURNING follows no order; the list given does.
        Ok(new
            .iter()
            .filter_map(|lead| added.iter().find(|row| row.linkedin_url == lead.url))
            .map(Lead::clone)
            .collect())
    }

    /// Fills in what is still unknown of `org`'s leads from the pages they were added from, in
    /// one statement: what is known already stays, as a scrape knows better.
    pub async fn remember_all(&self, org: &str, seen: &[Details], now: i64) -> worker::Result<()> {
        if seen.is_empty() {
            return Ok(());
        }
        let rows = json(seen)?;
        // Each column takes the value seen for the lead's profile, if it has none yet.
        let seen_as = |field: &str| {
            format!(
                "coalesce({field}, (SELECT value ->> '{field}' FROM json_each(?2)
                                    WHERE value ->> 'url' = leads.linkedin_url))"
            )
        };
        self.db
            .statement(
                &format!(
                    "UPDATE leads SET name = {}, headline = {}, location = {},
                                      picture_url = {}, updated_at = ?3
                     WHERE org_id = ?1
                       AND linkedin_url IN (SELECT value ->> 'url' FROM json_each(?2))",
                    seen_as("name"),
                    seen_as("headline"),
                    seen_as("location"),
                    seen_as("picture_url"),
                ),
                &[D1Type::Text(org), D1Type::Text(&rows), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Remembers what a scrape at `now` showed of `org`'s lead `id`: the name, only if it has
    /// none yet (the first seen sticks); the picture, the latest; the headline, the latest; and,
    /// for its first check (`looked_up`), that its latest post was looked up.
    pub fn remember_scrape(
        &self,
        org: &str,
        id: &str,
        seen: &Seen,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE leads SET name = coalesce(name, ?3), picture_url = coalesce(?4, picture_url),
                              headline = coalesce(?5, headline),
                              looked_up_at = CASE WHEN ?6 THEN ?7 ELSE looked_up_at END,
                              updated_at = ?7
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                optional(seen.name.as_deref()),
                optional(seen.picture_url.as_deref()),
                optional(seen.headline.as_deref()),
                D1Type::Boolean(seen.looked_up),
                ms(now),
            ],
        )
    }

    /// `org`'s leads `ids`, on the list or removed, in the order given.
    pub async fn all_of(&self, org: &str, ids: &[String]) -> worker::Result<Vec<Lead>> {
        let list = json(ids)?;
        let found: Vec<Lead> = self
            .db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads
                     WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&list)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter_map(|id| found.iter().find(|lead| &lead.id == id))
            .map(Lead::clone)
            .collect())
    }

    /// Gives `assignment.owner` at `now` `org`'s leads on the list whose id is one of
    /// `assignment.ids` or whose profile is one of `assignment.urls`; how many changed hands (one
    /// already theirs does not). In one batch, so a lead's engagements and proposals follow it at
    /// once:
    ///
    /// 1. what the previous owner had waiting or failed on its activities is cancelled, never to
    ///    go out as them (one being sent finishes; the new owner's own stay);
    /// 2. its proposals written but not yet settled go back to be written, by the new owner's
    ///    writer, in their voice;
    /// 3. the lead is the new owner's.
    pub async fn assign_leads_to_member(
        &self,
        org: &str,
        assignment: &Assignment<'_>,
        now: i64,
    ) -> worker::Result<usize> {
        let (ids_json, urls_json) = (json(assignment.ids)?, json(assignment.urls)?);
        let bound = [
            D1Type::Text(org),
            D1Type::Text(&ids_json),
            D1Type::Text(&urls_json),
            D1Type::Text(assignment.owner),
            ms(now),
        ];
        // The leads changing hands, as each statement before the last reads them: named, on the
        // list, not the new owner's yet.
        let changing_leads = "SELECT id FROM leads
            WHERE org_id = ?1 AND removed_at IS NULL AND owner_id <> ?4
              AND (id IN (SELECT value FROM json_each(?2))
                   OR linkedin_url IN (SELECT value FROM json_each(?3)))";
        let assignment_results = self
            .db
            .batch_results(vec![
                self.db.statement(
                    &format!(
                        "UPDATE schedules SET status = 'cancelled', error = NULL, updated_at = ?5
                         WHERE org_id = ?1 AND status IN ('scheduled', 'failed')
                           AND member_id <> ?4
                           AND proposal_id IN (
                               SELECT proposals.id FROM proposals
                               JOIN activities ON activities.id = proposals.activity_id
                               WHERE proposals.org_id = ?1
                                 AND activities.lead_id IN ({changing_leads}))"
                    ),
                    &bound,
                )?,
                self.db.statement(
                    &format!(
                        "UPDATE proposals
                         SET status = 'writing', lease_id = NULL, lease_until = NULL,
                             updated_at = ?5
                         WHERE org_id = ?1 AND status = 'written'
                           AND activity_id IN (
                               SELECT id FROM activities
                               WHERE org_id = ?1 AND settled_at IS NULL
                                 AND archived_at IS NULL
                                 AND lead_id IN ({changing_leads}))"
                    ),
                    &bound,
                )?,
                self.db.statement(
                    "UPDATE leads SET owner_id = ?4, updated_at = ?5
                     WHERE org_id = ?1 AND removed_at IS NULL AND owner_id <> ?4
                       AND (id IN (SELECT value FROM json_each(?2))
                            OR linkedin_url IN (SELECT value FROM json_each(?3)))",
                    &bound,
                )?,
            ])
            .await?;
        let leads_moved = assignment_results
            .last()
            .ok_or_else(|| worker::Error::RustError("a batch with no results".to_string()))?;
        changes(leads_moved)
    }

    /// Deletes (takes off `org`'s list) at `now` its leads, archived or not, whose id is one of
    /// `ids` or whose profile is one of `urls`, only those `owner` owns when given (a member
    /// removes their own; an admin, anyone's); how many there were.
    pub async fn remove(&self, org: &str, named: Named<'_>, now: i64) -> worker::Result<usize> {
        self.mark(org, Mark::Remove, named, now).await
    }

    /// Archives at `now` `org`'s leads on the list named as [`remove`](Self::remove) names them:
    /// out of runs and the review until unarchived; how many were on the list.
    pub async fn archive(&self, org: &str, named: Named<'_>, now: i64) -> worker::Result<usize> {
        self.mark(org, Mark::Archive, named, now).await
    }

    /// Puts back on `org`'s list at `now` its archived leads named as [`remove`](Self::remove)
    /// names them; how many were archived.
    pub async fn unarchive(&self, org: &str, named: Named<'_>, now: i64) -> worker::Result<usize> {
        self.mark(org, Mark::Unarchive, named, now).await
    }

    /// Does `mark` at `now` to `org`'s leads `named` that it applies to; how many it changed.
    async fn mark(
        &self,
        org: &str,
        mark: Mark,
        named: Named<'_>,
        now: i64,
    ) -> worker::Result<usize> {
        let (set, before) = mark.sql();
        let (ids, urls) = (json(named.ids)?, json(named.urls)?);
        let result = self
            .db
            .statement(
                &format!(
                    "UPDATE leads SET {set}, updated_at = ?4
                     WHERE org_id = ?1 AND removed_at IS NULL AND {before}
                       AND (id IN (SELECT value FROM json_each(?2))
                            OR linkedin_url IN (SELECT value FROM json_each(?3)))
                       AND (?5 IS NULL OR owner_id = ?5)"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(&ids),
                    D1Type::Text(&urls),
                    ms(now),
                    optional(named.owner),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }
}

/// The leads a change names: by id or by canonical profile, and only those `owner` owns when
/// given (`None` for an admin, who may change anyone's).
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub ids: &'a [String],
    pub urls: &'a [String],
    pub owner: Option<&'a str>,
}

/// Leads given to a member: named by id or by canonical profile, and the member they go to.
#[derive(Debug, Clone, Copy)]
pub struct Assignment<'a> {
    /// The leads' ids.
    pub ids: &'a [String],
    /// The leads' canonical profiles: "https://www.linkedin.com/in/jane-doe".
    pub urls: &'a [String],
    /// The member they go to.
    pub owner: &'a str,
}

/// What a change does to the leads it names, each only to one not removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Remove,
    Archive,
    Unarchive,
}

impl Mark {
    /// What it sets, `?4` being the moment, and what a lead must be for it to apply:
    ///
    /// | mark      | set                   | applies to         |
    /// | --------- | --------------------- | ------------------ |
    /// | remove    | removed_at = now      | any lead           |
    /// | archive   | archived_at = now     | one on the list    |
    /// | unarchive | archived_at = null    | one archived       |
    fn sql(self) -> (&'static str, &'static str) {
        match self {
            Mark::Remove => ("removed_at = ?4", "true"),
            Mark::Archive => ("archived_at = ?4", "archived_at IS NULL"),
            Mark::Unarchive => ("archived_at = NULL", "archived_at IS NOT NULL"),
        }
    }
}

/// What a scrape showed of its lead, each trimmed and not blank (the caller cleans them).
#[derive(Debug, Default)]
pub struct Seen {
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
    /// Whether this was its first check, which looks its latest post up.
    pub looked_up: bool,
}

/// A lead about to be added: its new id, and its canonical profile.
#[derive(Debug, Serialize)]
pub struct NewLead {
    pub id: String,
    pub url: String,
}
