//! The companies an org follows, one per LinkedIn company page, each assigned to a member or to
//! no one (docs/cloud.md, §2), and filled in with what HarvestAPI told of it (packages/core,
//! companies::Details). Removing one deletes it, and its links to its leads (employees.rs) with
//! it. See migrations/0052_companies.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::companies::{Details, page_of_id};

use super::{Db, changes, json, ms, number, optional};

pub struct Companies<'a> {
    pub(super) db: &'a Db,
}

/// A company, as the desktop and the extension read it: what HarvestAPI told of it, who it is
/// assigned to, and how many of the org's leads work there.
///
/// ```json
/// { "id": "…", "linkedinUrl": "https://www.linkedin.com/company/neuodev", "linkedinId": "76543210",
///   "name": "Neuodev", "industries": ["Software Development"], "employeeRange": "11-50", …,
///   "assigneeId": "…", "createdBy": "…", "lookedUpAt": 1767225600000, "leadCount": 3,
///   "tagIds": ["…"], "createdAt": 1767225500000, "updatedAt": 1767225600000 }
/// ```
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Company {
    pub id: String,
    /// Always canonical (packages/core, companies::canonical_url).
    pub linkedin_url: String,
    pub linkedin_id: Option<String>,
    pub name: Option<String>,
    pub tagline: Option<String>,
    pub description: Option<String>,
    pub website: Option<String>,
    pub logo_url: Option<String>,
    pub industries: Vec<String>,
    pub specialities: Vec<String>,
    pub employee_count: Option<i64>,
    pub employee_range: Option<String>,
    pub follower_count: Option<i64>,
    pub founded_year: Option<i64>,
    pub headquarters: Option<String>,
    pub company_type: Option<String>,
    pub phone: Option<String>,
    /// The member it is assigned to; `None` while no one is.
    pub assignee_id: Option<String>,
    pub created_by: String,
    /// When HarvestAPI last told of it; `None` until it has, which the desktop asks it for.
    pub looked_up_at: Option<i64>,
    /// How many of the org's leads on the list (or archived) work there.
    pub lead_count: i64,
    /// The org's company tags it has (models/tagging), in no order.
    pub tag_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A company as D1 answers it: as [`Company`], its lists as JSON text.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    linkedin_url: String,
    linkedin_id: Option<String>,
    name: Option<String>,
    tagline: Option<String>,
    description: Option<String>,
    website: Option<String>,
    logo_url: Option<String>,
    industries: String,
    specialities: String,
    employee_count: Option<i64>,
    employee_range: Option<String>,
    follower_count: Option<i64>,
    founded_year: Option<i64>,
    headquarters: Option<String>,
    company_type: Option<String>,
    phone: Option<String>,
    assignee_id: Option<String>,
    created_by: String,
    looked_up_at: Option<i64>,
    lead_count: i64,
    tag_ids: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    /// The company, its JSON lists read: `'["Software"]'` → `["Software"]`.
    fn company(self) -> worker::Result<Company> {
        let list = |what: &str, text: &str| -> worker::Result<Vec<String>> {
            serde_json::from_str(text).map_err(|error| {
                worker::Error::RustError(format!("company {}'s {what}: {error}", self.id))
            })
        };
        let industries = list("industries", &self.industries)?;
        let specialities = list("specialities", &self.specialities)?;
        let tag_ids = list("tags", &self.tag_ids)?;
        Ok(Company {
            id: self.id,
            linkedin_url: self.linkedin_url,
            linkedin_id: self.linkedin_id,
            name: self.name,
            tagline: self.tagline,
            description: self.description,
            website: self.website,
            logo_url: self.logo_url,
            industries,
            specialities,
            employee_count: self.employee_count,
            employee_range: self.employee_range,
            follower_count: self.follower_count,
            founded_year: self.founded_year,
            headquarters: self.headquarters,
            company_type: self.company_type,
            phone: self.phone,
            assignee_id: self.assignee_id,
            created_by: self.created_by,
            looked_up_at: self.looked_up_at,
            lead_count: self.lead_count,
            tag_ids,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// Reads D1's rows as companies.
fn companies(rows: Vec<Row>) -> worker::Result<Vec<Company>> {
    rows.into_iter().map(Row::company).collect()
}

/// The columns of a [`Row`], as its fields are named, from `companies`, each named with its
/// table, as a read may join `employees`, whose `created_at` is another; its lead count counts
/// the links to leads not removed, and its tags are a JSON list, `'["t1"]'`, `'[]'` for none.
const COMPANY: &str = "companies.id, companies.linkedin_url AS linkedinUrl,
    companies.linkedin_id AS linkedinId, companies.name, companies.tagline,
    companies.description, companies.website, companies.logo_url AS logoUrl,
    companies.industries, companies.specialities, companies.employee_count AS employeeCount,
    companies.employee_range AS employeeRange, companies.follower_count AS followerCount,
    companies.founded_year AS foundedYear, companies.headquarters,
    companies.company_type AS companyType, companies.phone,
    companies.assignee_id AS assigneeId, companies.created_by AS createdBy,
    companies.looked_up_at AS lookedUpAt,
    (SELECT count(*) FROM employees AS linked JOIN leads ON leads.id = linked.lead_id
     WHERE linked.company_id = companies.id AND leads.removed_at IS NULL) AS leadCount,
    (SELECT json_group_array(tag_id) FROM company_tag_links
     WHERE company_tag_links.company_id = companies.id) AS tagIds,
    companies.created_at AS createdAt, companies.updated_at AS updatedAt";

/// The most words a search matches on, so its statement stays within D1's 100 bound values.
pub const MAX_WORDS: usize = 20;

/// Whose companies a page lists: anyone's, one member's, or those assigned to no one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assigned<'a> {
    Anyone,
    To(&'a str),
    NoOne,
}

/// Which of an org's companies a page lists: those assigned as asked, holding every one of
/// `words` (lower-cased) in their name, tagline, industries, headquarters, website or page.
#[derive(Debug, Clone, Copy)]
pub struct Filter<'a> {
    pub assigned: Assigned<'a>,
    pub words: &'a [String],
}

/// One page of an org's companies, the latest added first: `total` matching across every page,
/// and the company the next page starts at, `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub companies: Vec<Company>,
    pub total: i64,
    pub next: Option<String>,
}

/// A company about to be added: its new id, its canonical page, and what the page it was added
/// from shows of it, each trimmed and none blank (the caller cleans them).
#[derive(Debug)]
pub struct NewCompany<'a> {
    pub id: &'a str,
    pub url: &'a str,
    pub name: Option<&'a str>,
    pub logo_url: Option<&'a str>,
}

#[derive(Deserialize)]
struct Count {
    total: i64,
}

impl Companies<'_> {
    /// Up to `limit` of `org`'s companies matching `filter`, the latest added first, from the
    /// company `from` on (the previous page's `next`; the first page when `None`). A `from` that
    /// isn't one of the org's companies gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        filter: Filter<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4 the assignee, ?5… the words. Which
        // assignment is kept is a fixed condition, the member's id a bound value.
        let (assigned, assignee) = match filter.assigned {
            Assigned::Anyone => ("true", None),
            Assigned::To(member) => ("assignee_id = ?4", Some(member)),
            Assigned::NoOne => ("assignee_id IS NULL", None),
        };
        let mut matching = format!("org_id = ?1 AND {assigned} AND ?4 IS ?4");
        for index in 0..filter.words.len() {
            matching.push_str(&format!(
                " AND instr(lower(coalesce(name, '') || ' ' || coalesce(tagline, '') || ' ' ||
                                 industries || ' ' || coalesce(headquarters, '') || ' ' ||
                                 coalesce(website, '') || ' ' || linkedin_url), ?{}) > 0",
                index + 5
            ));
        }
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
            optional(assignee),
        ];
        values.extend(filter.words.iter().map(|word| D1Type::Text(word)));

        // The latest first: from the cursor's (created_at, id) down.
        let after =
            "?2 IS NULL OR (created_at, id) <= (SELECT created_at, id FROM companies AS cursor
                     WHERE cursor.id = ?2 AND cursor.org_id = ?1)";
        let page = self.db.statement(
            &format!(
                "SELECT {COMPANY} FROM companies WHERE {matching} AND ({after})
                 ORDER BY created_at DESC, id DESC LIMIT ?3"
            ),
            &values,
        )?;
        // ?2 and ?3 unused here, but bound alike, so the words keep their numbers.
        let count = self.db.statement(
            &format!(
                "SELECT count(*) AS total FROM companies
                 WHERE {matching} AND ?2 IS ?2 AND ?3 IS ?3"
            ),
            &values,
        )?;
        // The page and the count read in one batch: one round trip, not two.
        let answers = self.db.batch_results(vec![page, count]).await?;
        let [page, count] = <[D1Result; 2]>::try_from(answers).map_err(|answers| {
            worker::Error::RustError(format!("a batch of 2 answered {}", answers.len()))
        })?;
        let mut companies = companies(page.results()?)?;
        let next = (companies.len() > limit)
            .then(|| companies.pop().map(|company| company.id))
            .flatten();
        let total = count
            .results::<Count>()?
            .first()
            .map_or(0, |count| count.total);
        Ok(Page {
            companies,
            total,
            next,
        })
    }

    /// `org`'s company `id`.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Company>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {COMPANY} FROM companies WHERE org_id = ?1 AND companies.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::company).transpose()
    }

    /// `org`'s company at the canonical page `url`, or, for a page named by LinkedIn's numeric
    /// id (`…/company/1035`), the one HarvestAPI gave that id, added by its slug.
    ///
    /// | stored                                   | found by                               |
    /// | ---------------------------------------- | -------------------------------------- |
    /// | `…/company/microsoft`, id `1035`         | `…/company/microsoft`, `…/company/1035` |
    /// | `…/company/1035`, id unknown             | `…/company/1035`                       |
    pub async fn find(&self, org: &str, url: &str) -> worker::Result<Option<Company>> {
        // "…/company/1035" → "1035", when what follows "/company/" is all digits.
        let id = url
            .rsplit('/')
            .next()
            .filter(|slug| !slug.is_empty() && slug.bytes().all(|byte| byte.is_ascii_digit()))
            .filter(|slug| page_of_id(slug) == url);
        // The page itself first, then the one with its id: ORDER BY false < true.
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {COMPANY} FROM companies
                     WHERE org_id = ?1 AND (linkedin_url = ?2 OR (?3 IS NOT NULL AND linkedin_id = ?3))
                     ORDER BY linkedin_url <> ?2 LIMIT 1"
                ),
                &[D1Type::Text(org), D1Type::Text(url), optional(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::company).transpose()
    }

    /// Adds `new` to `org`'s companies at `now`, added by `user` and assigned to `assignee`, and
    /// answers it. One at that page already stays as it is, its assignee too, only taking from
    /// the page what it doesn't know yet (its name, its logo).
    pub async fn add(
        &self,
        org: &str,
        new: &NewCompany<'_>,
        user: &str,
        assignee: Option<&str>,
        now: i64,
    ) -> worker::Result<Company> {
        // "WHERE true" lets SQLite tell the upsert's ON CONFLICT from a join's ON. A company
        // added already keeps what it has; only what is unknown is taken from the page.
        let written = self.db.statement(
            "INSERT INTO companies (id, org_id, linkedin_url, name, logo_url, assignee_id,
                                    created_by, created_at, updated_at)
             SELECT ?2, ?1, ?3, ?4, ?5, ?6, ?7, ?8, ?8 WHERE true
             ON CONFLICT (org_id, linkedin_url) DO UPDATE
                 SET name = coalesce(name, excluded.name),
                     logo_url = coalesce(logo_url, excluded.logo_url)",
            &[
                D1Type::Text(org),
                D1Type::Text(new.id),
                D1Type::Text(new.url),
                optional(new.name),
                optional(new.logo_url),
                optional(assignee),
                D1Type::Text(user),
                ms(now),
            ],
        )?;
        let read = self.db.statement(
            &format!("SELECT {COMPANY} FROM companies WHERE org_id = ?1 AND linkedin_url = ?2"),
            &[D1Type::Text(org), D1Type::Text(new.url)],
        )?;
        // Written and read back in one batch, as RETURNING can't count the leads.
        let answers = self.db.batch_results(vec![written, read]).await?;
        let rows: Vec<Row> = answers
            .last()
            .ok_or_else(|| worker::Error::RustError("D1 gave no result for the read".into()))?
            .results()?;
        companies(rows)?
            .pop()
            .ok_or_else(|| worker::Error::RustError(format!("company {} not read back", new.url)))
    }

    /// Stores at `now` what HarvestAPI told of `org`'s company `id`, cleaned (packages/core,
    /// `Details::cleaned`): it knows better than the page it was added from, so each detail it
    /// gives replaces what was known, and one it doesn't give leaves it. The company as it is
    /// now; `None` for no such company.
    pub async fn look_up(
        &self,
        org: &str,
        id: &str,
        details: &Details,
        now: i64,
    ) -> worker::Result<Option<Company>> {
        // The lists replace what was known only when HarvestAPI gave some.
        let list = |values: &[String]| -> worker::Result<Option<String>> {
            if values.is_empty() {
                Ok(None)
            } else {
                json(values).map(Some)
            }
        };
        let (industries, specialities) = (list(&details.industries)?, list(&details.specialities)?);
        let count = |value: Option<i64>| value.map_or(D1Type::Null, number);
        let result = self
            .db
            .statement(
                "UPDATE companies SET
                     linkedin_id = coalesce(?3, linkedin_id), name = coalesce(?4, name),
                     tagline = coalesce(?5, tagline), description = coalesce(?6, description),
                     website = coalesce(?7, website), logo_url = coalesce(?8, logo_url),
                     industries = coalesce(?9, industries),
                     specialities = coalesce(?10, specialities),
                     employee_count = coalesce(?11, employee_count),
                     employee_range = coalesce(?12, employee_range),
                     follower_count = coalesce(?13, follower_count),
                     founded_year = coalesce(?14, founded_year),
                     headquarters = coalesce(?15, headquarters),
                     company_type = coalesce(?16, company_type), phone = coalesce(?17, phone),
                     looked_up_at = ?18, updated_at = ?18
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    optional(details.linkedin_id.as_deref()),
                    optional(details.name.as_deref()),
                    optional(details.tagline.as_deref()),
                    optional(details.description.as_deref()),
                    optional(details.website.as_deref()),
                    optional(details.logo_url.as_deref()),
                    optional(industries.as_deref()),
                    optional(specialities.as_deref()),
                    count(details.employee_count),
                    optional(details.employee_range.as_deref()),
                    count(details.follower_count),
                    count(details.founded_year),
                    optional(details.headquarters.as_deref()),
                    optional(details.company_type.as_deref()),
                    optional(details.phone.as_deref()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.get(org, id).await
    }

    /// Assigns `org`'s company `id` at `now` to `assignee`, or to no one; the company as it is
    /// now, `None` for no such company.
    pub async fn assign(
        &self,
        org: &str,
        id: &str,
        assignee: Option<&str>,
        now: i64,
    ) -> worker::Result<Option<Company>> {
        let result = self
            .db
            .statement(
                "UPDATE companies SET assignee_id = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    optional(assignee),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.get(org, id).await
    }

    /// Deletes `org`'s company `id`, and its links to its leads with it; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM companies WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// `org`'s companies that its lead `lead` works at, in the order they were linked.
    pub async fn of_lead(&self, org: &str, lead: &str) -> worker::Result<Vec<Company>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {COMPANY} FROM companies
                     JOIN employees ON employees.company_id = companies.id
                     WHERE companies.org_id = ?1 AND employees.lead_id = ?2
                     ORDER BY employees.created_at, companies.id"
                ),
                &[D1Type::Text(org), D1Type::Text(lead)],
            )?
            .all()
            .await?
            .results()?;
        companies(rows)
    }

    /// Unassigns `org`'s companies from `user`, unless they are still one of its members; for
    /// the batch removing them (models/members.rs, `remove`), after the removal, as their issues
    /// are unassigned.
    pub(in crate::models) fn unassign_leaver(
        &self,
        org: &str,
        user: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE companies SET assignee_id = NULL
             WHERE org_id = ?1 AND assignee_id = ?2
               AND NOT EXISTS (SELECT 1 FROM members WHERE org_id = ?1 AND user_id = ?2)",
            &[D1Type::Text(org), D1Type::Text(user)],
        )
    }
}
