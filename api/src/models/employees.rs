//! Which of an org's leads work at which of its companies: many to many, linked and unlinked by
//! hand, from either side, by any member (docs/cloud.md, §2). A link goes with either end. See
//! migrations/0052_companies.sql.

use worker::{D1Result, D1Type};

use super::leads::Lead;
use super::{Db, changes, json, ms, optional};

pub struct Employees<'a> {
    pub(super) db: &'a Db,
}

/// The leads a link names: by id or by canonical profile.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub ids: &'a [String],
    pub urls: &'a [String],
}

/// One page of a company's leads, in the order they were linked: `total` across every page, and
/// the lead the next page starts at, `None` after the last.
#[derive(Debug, serde::Serialize)]
pub struct Page {
    pub leads: Vec<Lead>,
    pub total: i64,
    pub next: Option<String>,
}

#[derive(serde::Deserialize)]
struct Count {
    total: i64,
}

/// The columns of a [`Lead`], as its fields are named, from `leads` (as models/leads.rs reads
/// them, each named with its table, as these reads join `employees`), its own tags and its
/// companies' tags each as a JSON list. The companies' are read through `links`, another name for
/// `employees`, so they never mix with the one link these reads join.
const LEAD: &str = "leads.id, leads.owner_id AS ownerId, leads.linkedin_url AS linkedinUrl,
                    leads.name, leads.picture_url AS pictureUrl, leads.headline, leads.location,
                    leads.created_at AS createdAt, leads.removed_at AS removedAt,
                    leads.archived_at AS archivedAt,
                    (SELECT json_group_array(tag_id) FROM lead_tag_links
                     WHERE lead_tag_links.lead_id = leads.id) AS tagIds,
                    (SELECT json_group_array(DISTINCT company_tag_links.tag_id) FROM employees links
                     JOIN company_tag_links ON company_tag_links.company_id = links.company_id
                     WHERE links.lead_id = leads.id) AS companyTagIds";

impl Employees<'_> {
    /// Links `org`'s leads `named`, on the list or archived, to its company `company`, as `user`
    /// at `now`; how many were linked anew (one linked already, removed or not the org's is
    /// not).
    ///
    /// | lead named          | linked |
    /// | ------------------- | ------ |
    /// | on the list         | yes    |
    /// | archived            | yes    |
    /// | linked already      | no     |
    /// | removed, or unknown | no     |
    pub async fn link(
        &self,
        org: &str,
        company: &str,
        named: Named<'_>,
        user: &str,
        now: i64,
    ) -> worker::Result<usize> {
        let (ids, urls) = (json(named.ids)?, json(named.urls)?);
        // The company must be the org's: the composite foreign key would refuse another's, and
        // the WHERE keeps a whole list from failing on it.
        let result = self
            .db
            .statement(
                "INSERT OR IGNORE INTO employees (org_id, company_id, lead_id, created_by, created_at)
                 SELECT ?1, ?2, leads.id, ?5, ?6 FROM leads
                 WHERE leads.org_id = ?1 AND leads.removed_at IS NULL
                   AND (leads.id IN (SELECT value FROM json_each(?3))
                        OR leads.linkedin_url IN (SELECT value FROM json_each(?4)))
                   AND EXISTS (SELECT 1 FROM companies WHERE org_id = ?1 AND id = ?2)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(company),
                    D1Type::Text(&ids),
                    D1Type::Text(&urls),
                    D1Type::Text(user),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }

    /// Unlinks `org`'s leads `named` from its company `company`; how many were linked.
    pub async fn unlink(
        &self,
        org: &str,
        company: &str,
        named: Named<'_>,
    ) -> worker::Result<usize> {
        let (ids, urls) = (json(named.ids)?, json(named.urls)?);
        let result = self
            .db
            .statement(
                "DELETE FROM employees
                 WHERE org_id = ?1 AND company_id = ?2
                   AND lead_id IN (SELECT id FROM leads WHERE org_id = ?1
                                   AND (id IN (SELECT value FROM json_each(?3))
                                        OR linkedin_url IN (SELECT value FROM json_each(?4))))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(company),
                    D1Type::Text(&ids),
                    D1Type::Text(&urls),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }

    /// Up to `limit` of the leads of `org`'s company `company`, on the list or archived, in the
    /// order they were linked, from the lead `from` on (the previous page's `next`; the first
    /// page when `None`). A `from` not linked to it gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        company: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the company, ?3 the cursor, ?4 how many to read.
        let values = [
            D1Type::Text(org),
            D1Type::Text(company),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
        ];
        let linked = "employees.org_id = ?1 AND employees.company_id = ?2
                      AND leads.removed_at IS NULL";
        let after = "?3 IS NULL OR (employees.created_at, employees.lead_id) >=
                     (SELECT created_at, lead_id FROM employees AS cursor
                      WHERE cursor.company_id = ?2 AND cursor.lead_id = ?3)";
        let page = self.db.statement(
            &format!(
                "SELECT {LEAD} FROM employees JOIN leads ON leads.id = employees.lead_id
                 WHERE {linked} AND ({after})
                 ORDER BY employees.created_at, employees.lead_id LIMIT ?4"
            ),
            &values,
        )?;
        // ?3 and ?4 unused here, but bound alike.
        let count = self.db.statement(
            &format!(
                "SELECT count(*) AS total FROM employees JOIN leads ON leads.id = employees.lead_id
                 WHERE {linked} AND ?3 IS ?3 AND ?4 IS ?4"
            ),
            &values,
        )?;
        // The page and the count read in one batch: one round trip, not two.
        let answers = self.db.batch_results(vec![page, count]).await?;
        let [page, count] = <[D1Result; 2]>::try_from(answers).map_err(|answers| {
            worker::Error::RustError(format!("a batch of 2 answered {}", answers.len()))
        })?;
        let mut leads: Vec<Lead> = page.results()?;
        let next = (leads.len() > limit)
            .then(|| leads.pop().map(|lead| lead.id))
            .flatten();
        let total = count
            .results::<Count>()?
            .first()
            .map_or(0, |count| count.total);
        Ok(Page { leads, total, next })
    }
}
