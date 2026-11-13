//! The MCP tools on the org's companies and the leads who work at each: one tool per `AppState`
//! action (state/companies.rs), as the window's commands are (commands/companies.rs). A table of
//! tools of its own, `companies_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Removed, Server, message};
use crate::models::companies::{Company, CompanyLeads, CompanyPage};
use crate::remote::companies::{CompanyFilter, Followed};
use crate::state::companies::NewCompany;

/// How many companies, or a company's leads, a page holds when Claude asks for none.
const COMPANIES_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompaniesArgs {
    /// Which companies; all when left out.
    #[serde(default)]
    pub filter: CompanyFilter,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many companies, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanyArgs {
    /// The company's id, from list_companies or find_company.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindCompanyArgs {
    /// A LinkedIn company page, or any of its subpages, in any form.
    pub page: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssignCompanyArgs {
    /// The company's id.
    pub id: String,
    /// The member it goes to (a user id from list_org_members); null for no one.
    pub assignee_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanyLeadsArgs {
    /// The company's id.
    pub id: String,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many leads, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkArgs {
    /// The company's id.
    pub company_id: String,
    /// The leads, each its id (from list_leads) or its LinkedIn profile in any form; at most 500.
    pub leads: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadArgs {
    /// The lead's id, from list_leads or find_lead.
    pub lead_id: String,
}

/// A company found at a page, or null.
#[derive(Debug, Serialize, JsonSchema)]
pub struct FoundCompany {
    pub company: Option<Company>,
}

/// The companies a lead works at.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CompanyList {
    pub companies: Vec<Company>,
}

/// The item HarvestAPI returned for a company, as received; null before its first look-up.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CompanyItem {
    pub item: Value,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Linked {
    /// How many leads were linked anew: one linked already, or no lead of the org's, is not.
    pub linked: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Unlinked {
    /// How many of the leads named were linked.
    pub unlinked: usize,
}

#[tool_router(router = companies_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the companies the org follows, the latest added first: each its LinkedIn page, what HarvestAPI told of it (name, tagline, description, website, logo, industries, specialities, employee count and declared range, followers, founding year, headquarters, type, phone; `lookedUpAt` null while it is still being looked up), the member assigned it (`assigneeId`, a user id from list_org_members), its company tags (`tagIds`, from list_subject_tags) and how many of the org's leads work there (`leadCount`). Keep to `filter`: `search` words, and `assignee` (\"me\", \"none\", or a user id). Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_companies(
        &self,
        Parameters(args): Parameters<CompaniesArgs>,
    ) -> Result<Json<CompanyPage>, String> {
        let limit = args.limit.unwrap_or(COMPANIES_PAGE);
        let page = self
            .state
            .companies(&args.filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(description = "One company the org follows, by its id.")]
    async fn get_company(
        &self,
        Parameters(args): Parameters<CompanyArgs>,
    ) -> Result<Json<Company>, String> {
        let company = self.state.company(&args.id).await.map_err(message)?;
        Ok(Json(company))
    }

    #[tool(
        description = "The company the org follows at a LinkedIn company page (or any of its subpages: its people, its posts), in any form; `company` null when it follows none there."
    )]
    async fn find_company(
        &self,
        Parameters(args): Parameters<FindCompanyArgs>,
    ) -> Result<Json<FoundCompany>, String> {
        let company = self.state.find_company(&args.page).await.map_err(message)?;
        Ok(Json(FoundCompany { company }))
    }

    #[tool(
        description = "Follows a company from its LinkedIn page (`page`, any of its pages, in any form), assigned to the user, with the `name` and `logoUrl` the page shows if known. It is looked up on HarvestAPI in the background, billed to the org's Apify account (about $0.004): its details land within a minute (get_company; `lookedUpAt` set). One followed already is answered as it is (`added` false). Link the leads who work there with link_leads_to_company. Only when the user asks."
    )]
    async fn follow_company(
        &self,
        Parameters(company): Parameters<NewCompany>,
    ) -> Result<Json<Followed>, String> {
        let followed = self.state.follow_company(&company).await.map_err(message)?;
        Ok(Json(followed))
    }

    #[tool(
        description = "Looks a company up on HarvestAPI again, now, waiting for it (up to a few minutes), billed to the org's Apify account (about $0.004): for one whose look-up failed (`lookedUpAt` still null a while after it was followed) or that changed on LinkedIn. Returns the company as it stands after. Only when the user asks."
    )]
    async fn look_up_company(
        &self,
        Parameters(args): Parameters<CompanyArgs>,
    ) -> Result<Json<Company>, String> {
        let company = self
            .state
            .look_up_company(&args.id)
            .await
            .map_err(message)?;
        Ok(Json(company))
    }

    #[tool(
        description = "The item HarvestAPI returned at a company's last look-up, whole, as received (`item`; null before its first): its locations, funding rounds, logos and anything get_company leaves out."
    )]
    async fn get_company_item(
        &self,
        Parameters(args): Parameters<CompanyArgs>,
    ) -> Result<Json<CompanyItem>, String> {
        let item = self.state.company_item(&args.id).await.map_err(message)?;
        Ok(Json(CompanyItem { item }))
    }

    #[tool(
        description = "Assigns a company to a member (`assigneeId`, a user id from list_org_members), or to no one (null). Returns the company."
    )]
    async fn assign_company(
        &self,
        Parameters(args): Parameters<AssignCompanyArgs>,
    ) -> Result<Json<Company>, String> {
        let company = self
            .state
            .assign_company(&args.id, args.assignee_id.as_deref())
            .await
            .map_err(message)?;
        Ok(Json(company))
    }

    #[tool(
        description = "Stops following a company: it, its tags and its links to its leads go; the leads stay leads. Only when the user asks to remove it."
    )]
    async fn remove_company(
        &self,
        Parameters(args): Parameters<CompanyArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_company(&args.id).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "A page of the leads who work at a company (on the list or archived), in the order they were linked, each as list_leads gives it. Page with `cursor` set to the previous page's `next` (null after the last page)."
    )]
    async fn list_company_leads(
        &self,
        Parameters(args): Parameters<CompanyLeadsArgs>,
    ) -> Result<Json<CompanyLeads>, String> {
        let limit = args.limit.unwrap_or(COMPANIES_PAGE);
        let page = self
            .state
            .company_leads(&args.id, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "Links leads to a company they work at (a lead may work at several): each lead by its id or its LinkedIn profile, which must be one of the org's leads already (add_leads first). Returns how many were linked anew."
    )]
    async fn link_leads_to_company(
        &self,
        Parameters(args): Parameters<LinkArgs>,
    ) -> Result<Json<Linked>, String> {
        let linked = self
            .state
            .link_leads(&args.company_id, &args.leads)
            .await
            .map_err(message)?;
        Ok(Json(Linked { linked }))
    }

    #[tool(
        description = "Unlinks leads from a company (they no longer work there), each by its id or its LinkedIn profile; they stay leads. Returns how many were linked."
    )]
    async fn unlink_leads_from_company(
        &self,
        Parameters(args): Parameters<LinkArgs>,
    ) -> Result<Json<Unlinked>, String> {
        let unlinked = self
            .state
            .unlink_leads(&args.company_id, &args.leads)
            .await
            .map_err(message)?;
        Ok(Json(Unlinked { unlinked }))
    }

    #[tool(description = "The companies a lead works at, in the order they were linked.")]
    async fn list_lead_companies(
        &self,
        Parameters(args): Parameters<LeadArgs>,
    ) -> Result<Json<CompanyList>, String> {
        let companies = self
            .state
            .lead_companies(&args.lead_id)
            .await
            .map_err(message)?;
        Ok(Json(CompanyList { companies }))
    }
}
