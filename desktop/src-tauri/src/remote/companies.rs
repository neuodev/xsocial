//! The org's companies on the API (api/src/companies.rs): followed from a page, looked up on
//! HarvestAPI by the desktop (src/companies.rs), assigned, linked to the leads who work there,
//! read into the app's types (models/companies.rs).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::models::companies::{Company, CompanyLeads, CompanyPage};
use crate::remote::{Remote, query};
use crate::state::Error;
use xsocial_core::companies::Details;

/// What following answered: the company, and whether it is new (`false`: followed already).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Followed {
    pub company: Company,
    pub added: bool,
}

#[derive(Deserialize)]
struct Found {
    company: Option<Company>,
}

#[derive(Deserialize)]
struct Companies {
    companies: Vec<Company>,
}

#[derive(Deserialize)]
struct Linked {
    linked: usize,
}

#[derive(Deserialize)]
struct Unlinked {
    unlinked: usize,
}

/// Which companies a page lists. In JSON: `{ "search": "acme cloud", "assignee": "me" }`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanyFilter {
    /// Words each company holds in its name, tagline, industries, headquarters, website or page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// Whose: "me" for the user's own, "none" for no one's, or a member's user id (from
    /// list_org_members); anyone's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
}

impl Remote {
    /// Up to `limit` of the org's companies matching `filter`, the latest added first, from the
    /// company `from` on (the previous page's `next`).
    pub async fn companies(
        &self,
        filter: &CompanyFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CompanyPage, Error> {
        self.get(&query(
            "/companies",
            &[
                ("search", filter.search.clone()),
                ("assignee", filter.assignee.clone()),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// The org's company `id`; `None` when there is no such company.
    pub async fn company(&self, id: &str) -> Result<Option<Company>, Error> {
        self.maybe(&format!("/companies/{}", segment(id))).await
    }

    /// The company of the page `url`, or any of its subpages, in any form; `None` when the org
    /// follows none there.
    pub async fn find_company(&self, url: &str) -> Result<Option<Company>, Error> {
        let path = query("/companies/find", &[("profile", Some(url.to_string()))]);
        let found: Found = self.get(&path).await?;
        Ok(found.company)
    }

    /// Follows the company of `page` (any of its pages, in any form), assigned to the member,
    /// with what the page showed of it; one followed already is answered as it is.
    pub async fn follow_company(
        &self,
        page: &str,
        name: Option<&str>,
        logo_url: Option<&str>,
    ) -> Result<Followed, Error> {
        let body = json!({ "page": page, "name": name, "logoUrl": logo_url });
        self.post("/companies", body).await
    }

    /// Stores what HarvestAPI told of the company `id`: the details read, and its item as
    /// received; and what Apify charged for it, in US dollars, for the usage chart. `None` when
    /// there is no such company (removed meanwhile).
    pub async fn look_up_company(
        &self,
        id: &str,
        details: &Details,
        raw: &Value,
        cost_usd: f64,
    ) -> Result<Option<Company>, Error> {
        let body = json!({ "details": details, "raw": raw, "costUsd": cost_usd });
        self.put_or_missing(&format!("/companies/{}/details", segment(id)), body)
            .await
    }

    /// The item HarvestAPI returned at the company `id`'s last look-up, as received; null before
    /// its first. `None` when there is no such company.
    pub async fn company_item(&self, id: &str) -> Result<Option<Value>, Error> {
        self.maybe(&format!("/companies/{}/raw", segment(id))).await
    }

    /// Assigns the company `id` to the member `assignee`, or to no one; `None` when there is no
    /// such company.
    pub async fn assign_company(
        &self,
        id: &str,
        assignee: Option<&str>,
    ) -> Result<Option<Company>, Error> {
        let body = json!({ "assigneeId": assignee });
        self.put_or_missing(&format!("/companies/{}/assignee", segment(id)), body)
            .await
    }

    /// Stops following the company `id`, unlinking its leads (who stay leads); whether there was
    /// one.
    pub async fn remove_company(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/companies/{}", segment(id))).await
    }

    /// Up to `limit` of the leads of the company `id`, in the order they were linked, from the
    /// lead `from` on; `None` when there is no such company.
    pub async fn company_leads(
        &self,
        id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<Option<CompanyLeads>, Error> {
        self.maybe(&query(
            &format!("/companies/{}/leads", segment(id)),
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.to_string())),
            ],
        ))
        .await
    }

    /// Links `leads` (each an id or a profile in any form) to the company `id`; how many were
    /// linked anew. `None` when there is no such company.
    pub async fn link_leads(&self, id: &str, leads: &[String]) -> Result<Option<usize>, Error> {
        let path = format!("/companies/{}/leads", segment(id));
        let linked: Option<Linked> = self
            .post_or_missing(&path, json!({ "leads": leads }))
            .await?;
        Ok(linked.map(|linked| linked.linked))
    }

    /// Unlinks `leads` from the company `id`; how many were linked. `None` when there is no such
    /// company.
    pub async fn unlink_leads(&self, id: &str, leads: &[String]) -> Result<Option<usize>, Error> {
        let path = format!("/companies/{}/leads/remove", segment(id));
        let unlinked: Option<Unlinked> = self
            .post_or_missing(&path, json!({ "leads": leads }))
            .await?;
        Ok(unlinked.map(|unlinked| unlinked.unlinked))
    }

    /// The companies the lead `id` works at, in the order they were linked.
    pub async fn lead_companies(&self, id: &str) -> Result<Vec<Company>, Error> {
        let companies: Companies = self
            .get(&format!("/leads/{}/companies", segment(id)))
            .await?;
        Ok(companies.companies)
    }
}
