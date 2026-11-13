//! The window's commands on the org's companies and the leads who work at each: thin wrappers
//! over `AppState`'s actions (state/companies.rs), which the MCP tools wrap too
//! (mcp/companies.rs). The window and the extension's panel call them through `api.ts`.

use std::sync::Arc;

use serde_json::Value;
use tauri::State;

use super::Result;
use crate::models::companies::{Company, CompanyLeads, CompanyPage};
use crate::remote::companies::{CompanyFilter, Followed};
use crate::state::AppState;
use crate::state::companies::NewCompany;

/// How many companies, or a company's leads, a page of a list holds.
const COMPANIES_PAGE: u32 = 50;

/// A page of the companies matching `filter`, from the company `from` on.
#[tauri::command]
pub async fn companies(
    state: State<'_, Arc<AppState>>,
    filter: CompanyFilter,
    from: Option<String>,
) -> Result<CompanyPage> {
    state
        .companies(&filter, from.as_deref(), COMPANIES_PAGE)
        .await
}

/// One company, for its page.
#[tauri::command]
pub async fn company(state: State<'_, Arc<AppState>>, id: String) -> Result<Company> {
    state.company(&id).await
}

/// The company followed at a page (any of its pages), or null.
#[tauri::command]
pub async fn find_company(
    state: State<'_, Arc<AppState>>,
    page: String,
) -> Result<Option<Company>> {
    state.find_company(&page).await
}

#[tauri::command]
pub async fn follow_company(
    state: State<'_, Arc<AppState>>,
    company: NewCompany,
) -> Result<Followed> {
    state.follow_company(&company).await
}

#[tauri::command]
pub async fn look_up_company(state: State<'_, Arc<AppState>>, id: String) -> Result<Company> {
    state.look_up_company(&id).await
}

/// The item HarvestAPI returned for a company, as received.
#[tauri::command]
pub async fn company_item(state: State<'_, Arc<AppState>>, id: String) -> Result<Value> {
    state.company_item(&id).await
}

#[tauri::command]
pub async fn assign_company(
    state: State<'_, Arc<AppState>>,
    id: String,
    assignee_id: Option<String>,
) -> Result<Company> {
    state.assign_company(&id, assignee_id.as_deref()).await
}

#[tauri::command]
pub async fn remove_company(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_company(&id).await
}

/// A page of a company's leads, from the lead `from` on.
#[tauri::command]
pub async fn company_leads(
    state: State<'_, Arc<AppState>>,
    id: String,
    from: Option<String>,
) -> Result<CompanyLeads> {
    state
        .company_leads(&id, from.as_deref(), COMPANIES_PAGE)
        .await
}

#[tauri::command]
pub async fn link_leads(
    state: State<'_, Arc<AppState>>,
    id: String,
    leads: Vec<String>,
) -> Result<usize> {
    state.link_leads(&id, &leads).await
}

#[tauri::command]
pub async fn unlink_leads(
    state: State<'_, Arc<AppState>>,
    id: String,
    leads: Vec<String>,
) -> Result<usize> {
    state.unlink_leads(&id, &leads).await
}

/// The companies a lead works at.
#[tauri::command]
pub async fn lead_companies(state: State<'_, Arc<AppState>>, id: String) -> Result<Vec<Company>> {
    state.lead_companies(&id).await
}
