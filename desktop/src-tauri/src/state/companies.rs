//! The actions on the org's companies and the leads who work at each: each lives once, here, on
//! `AppState`; the window's commands (commands/companies.rs) and the MCP tools
//! (mcp/companies.rs) are thin wrappers over them, as the projects' are (state/projects.rs).
//!
//! Following a company answers at once, and looks it up on HarvestAPI in the background
//! (src/companies.rs), with the org's Apify token: its details land a few seconds later, and the
//! window hears of them (`notify`), as it does of every change here.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{AppState, Error, Notify, Topic};
use crate::account::Account;
use crate::apify::Apify;
use crate::companies;
use crate::models::companies::{Company, CompanyLeads, CompanyPage, canonical_url};
use crate::remote::companies::{CompanyFilter, Followed};

/// The most companies, or a company's leads, one page holds.
pub const MAX_COMPANIES_PAGE: u32 = 100;

/// The most leads one call links or unlinks (api/src/companies.rs, `MAX_LEADS`).
pub const MAX_LINKED: usize = 500;

/// A company page as the window, the agent or the extension follows it: its page (any of them,
/// in any form), and what that page showed of it.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCompany {
    /// Its LinkedIn page, or any of its subpages (its people, its posts), in any form:
    /// "linkedin.com/company/neuodev".
    pub page: String,
    /// Its name, as the page shows it, until HarvestAPI tells.
    #[serde(default)]
    pub name: Option<String>,
    /// Its logo, as the page shows it.
    #[serde(default)]
    pub logo_url: Option<String>,
}

impl AppState {
    /// Up to `limit` (at most 100) of the org's companies matching `filter`, the latest added
    /// first, from the company `from` on (the previous page's `next`).
    pub async fn companies(
        &self,
        filter: &CompanyFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CompanyPage, Error> {
        let limit = limit.clamp(1, MAX_COMPANIES_PAGE);
        self.account.remote()?.companies(filter, from, limit).await
    }

    /// The org's company `id`.
    pub async fn company(&self, id: &str) -> Result<Company, Error> {
        self.account
            .remote()?
            .company(id)
            .await?
            .ok_or_else(no_such_company)
    }

    /// The company the org follows at `page` (any of its pages, in any form); `None` when it
    /// follows none there. Refused for what is no company page.
    pub async fn find_company(&self, page: &str) -> Result<Option<Company>, Error> {
        let url = company_page(page)?;
        self.account.remote()?.find_company(&url).await
    }

    /// Follows the company of `new.page`, assigned to the user, and, while it was never looked
    /// up, looks it up on HarvestAPI in the background (src/companies.rs). One followed already
    /// is answered as it is (`added: false`). Refused for what is no company page.
    pub async fn follow_company(&self, new: &NewCompany) -> Result<Followed, Error> {
        let url = company_page(&new.page)?;
        let followed = self
            .account
            .remote()?
            .follow_company(&url, new.name.as_deref(), new.logo_url.as_deref())
            .await?;
        (self.notify)(&[Topic::Companies]);

        // Never looked up (new, or its last look-up failed): ask HarvestAPI, without waiting.
        if followed.company.looked_up_at.is_none() {
            let (account, notify) = (self.account.clone(), self.notify.clone());
            let id = followed.company.id.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = look_up(&account, &notify, &id).await {
                    let context = json!({ "company": id });
                    crate::logs::record(
                        crate::logs::Level::Warn,
                        "company-look-up-failed",
                        &error.0,
                        context,
                    );
                }
            });
        }
        Ok(followed)
    }

    /// Looks the company `id` up on HarvestAPI again, now, and answers it as it stands after:
    /// for one whose look-up failed, or that changed on LinkedIn. Billed to the org's Apify
    /// account (about $0.004). Refused without an Apify token.
    pub async fn look_up_company(&self, id: &str) -> Result<Company, Error> {
        look_up(&self.account, &self.notify, id).await
    }

    /// The item HarvestAPI returned at the company `id`'s last look-up, as received; null before
    /// its first.
    pub async fn company_item(&self, id: &str) -> Result<Value, Error> {
        self.account
            .remote()?
            .company_item(id)
            .await?
            .ok_or_else(no_such_company)
    }

    /// Assigns the company `id` to the member `assignee` (a user id), or to no one.
    pub async fn assign_company(&self, id: &str, assignee: Option<&str>) -> Result<Company, Error> {
        let assigned = self
            .account
            .remote()?
            .assign_company(id, assignee)
            .await?
            .ok_or_else(no_such_company)?;
        (self.notify)(&[Topic::Companies]);
        Ok(assigned)
    }

    /// Stops following the company `id`, unlinking its leads, who stay leads; whether there was
    /// one.
    pub async fn remove_company(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_company(id).await?;
        if removed {
            // Its leads lose its tags (`Lead::company_tag_ids`): read again for searching.
            self.changed_leads();
            (self.notify)(&[Topic::Companies]);
        }
        Ok(removed)
    }

    /// Up to `limit` (at most 100) of the leads of the company `id`, in the order they were
    /// linked, from the lead `from` on.
    pub async fn company_leads(
        &self,
        id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CompanyLeads, Error> {
        let limit = limit.clamp(1, MAX_COMPANIES_PAGE);
        self.account
            .remote()?
            .company_leads(id, from, limit)
            .await?
            .ok_or_else(no_such_company)
    }

    /// Links `leads` (each a lead's id, or its profile in any form) to the company `id`; how many
    /// were linked anew: one linked already, or no lead of the org's, is not.
    pub async fn link_leads(&self, id: &str, leads: &[String]) -> Result<usize, Error> {
        let leads = within_limit(leads)?;
        let linked = self
            .account
            .remote()?
            .link_leads(id, leads)
            .await?
            .ok_or_else(no_such_company)?;
        // The leads linked take on its tags: read again for searching.
        self.changed_leads();
        (self.notify)(&[Topic::Companies]);
        Ok(linked)
    }

    /// Unlinks `leads`, named as [`link_leads`](Self::link_leads) names them, from the company
    /// `id`; how many were linked.
    pub async fn unlink_leads(&self, id: &str, leads: &[String]) -> Result<usize, Error> {
        let leads = within_limit(leads)?;
        let unlinked = self
            .account
            .remote()?
            .unlink_leads(id, leads)
            .await?
            .ok_or_else(no_such_company)?;
        // The leads unlinked lose its tags: read again for searching.
        self.changed_leads();
        (self.notify)(&[Topic::Companies]);
        Ok(unlinked)
    }

    /// The companies the lead `id` works at, in the order they were linked.
    pub async fn lead_companies(&self, id: &str) -> Result<Vec<Company>, Error> {
        self.account.remote()?.lead_companies(id).await
    }
}

/// Looks the company `id` up on HarvestAPI with the org's Apify token and stores what it told,
/// then tells the window: for [`AppState::look_up_company`], and in the background after a
/// company is followed, where only the account and `notify` are at hand.
async fn look_up(account: &Arc<Account>, notify: &Notify, id: &str) -> Result<Company, Error> {
    let remote = account.remote()?;
    let company = remote.company(id).await?.ok_or_else(no_such_company)?;
    let Some(token) = remote.apify_token().await? else {
        return Err(Error(
            "add your Apify API token in Settings first".to_string(),
        ));
    };

    let apify = Apify::with_timeout(token, companies::RUN_TIMEOUT);
    let found = companies::look_up(&apify, &company.linkedin_url)
        .await
        .map_err(Error)?;
    let stored = remote
        .look_up_company(id, &found.details, &found.raw, found.cost_usd)
        .await?
        .ok_or_else(no_such_company)?;
    notify(&[Topic::Companies]);
    Ok(stored)
}

/// The canonical company page of `page`, or why it isn't one.
///
///   "linkedin.com/company/NeuoDev/people" → "https://www.linkedin.com/company/neuodev"
///   "linkedin.com/in/jane-doe"            → "not a LinkedIn company page: linkedin.com/in/jane-doe"
fn company_page(page: &str) -> Result<String, Error> {
    canonical_url(page).ok_or_else(|| Error(format!("not a LinkedIn company page: {page}")))
}

/// `leads`, or why there are too many for one call.
fn within_limit(leads: &[String]) -> Result<&[String], Error> {
    if leads.len() > MAX_LINKED {
        return Err(Error(format!(
            "at most {MAX_LINKED} leads at a time: send the rest after"
        )));
    }
    Ok(leads)
}

fn no_such_company() -> Error {
    Error("no such company".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::tagging::Subject;
    use crate::state::tests::cloud_app;

    #[test]
    fn reads_any_form_of_a_company_page() {
        assert_eq!(
            company_page("linkedin.com/company/NeuoDev/people").unwrap(),
            "https://www.linkedin.com/company/neuodev"
        );
        assert!(company_page("linkedin.com/in/jane-doe").is_err());
    }

    // The user follows a company (no Apify token here, so it stays to be looked up), finds it by
    // another of its pages, assigns it to no one and back, links a lead to it from the company's
    // side, tags both, reads the lead's companies, then stops following it, the lead staying.
    #[tokio::test]
    async fn follows_a_company_and_links_its_leads() {
        let (app, _) = cloud_app().await;
        let new = NewCompany {
            page: "linkedin.com/company/NeuoDev/people/".to_string(),
            name: Some("Neuodev".to_string()),
            logo_url: None,
        };

        let followed = app.follow_company(&new).await.unwrap();
        let again = app.follow_company(&new).await.unwrap();
        let id = followed.company.id.clone();
        assert!(followed.added);
        assert!(!again.added);
        assert_eq!(followed.company.name.as_deref(), Some("Neuodev"));
        let found = app
            .find_company("https://www.linkedin.com/company/neuodev/posts/")
            .await
            .unwrap();
        assert_eq!(found.map(|company| company.id), Some(id.clone()));
        assert!(app.find_company("linkedin.com/in/jane-doe").await.is_err());

        let unassigned = app.assign_company(&id, None).await.unwrap();
        assert_eq!(unassigned.assignee_id, None);
        let mine = CompanyFilter {
            assignee: Some("me".to_string()),
            ..CompanyFilter::default()
        };
        assert!(
            app.companies(&mine, None, 50)
                .await
                .unwrap()
                .companies
                .is_empty()
        );

        let remote = app.account.remote().unwrap();
        let added = remote
            .add_leads("linkedin.com/in/jane-doe", &[])
            .await
            .unwrap();
        let lead = added.leads.first().unwrap().id.clone();
        let linked = app
            .link_leads(&id, &["linkedin.com/in/jane-doe".to_string()])
            .await
            .unwrap();
        assert_eq!(linked, 1);
        let leads = app.company_leads(&id, None, 50).await.unwrap();
        assert_eq!(
            leads.leads.first().map(|lead| lead.id.clone()),
            Some(lead.clone())
        );

        let champion = app
            .add_subject_tag(Subject::Lead, "Champion", "Pushes for us inside.")
            .await
            .unwrap();
        let tagged = app
            .tag_lead(&lead, std::slice::from_ref(&champion.id))
            .await
            .unwrap();
        assert_eq!(tagged.tag_ids, [champion.id]);
        let hiring = app
            .add_subject_tag(Subject::Company, "Hiring", "Has open roles.")
            .await
            .unwrap();
        let tagged = app
            .tag_company(&id, std::slice::from_ref(&hiring.id))
            .await
            .unwrap();
        assert_eq!(tagged.tag_ids, [hiring.id]);

        let of_lead = app.lead_companies(&lead).await.unwrap();
        assert_eq!(of_lead.len(), 1);
        assert_eq!(app.company_item(&id).await.unwrap(), Value::Null);
        assert!(app.look_up_company(&id).await.is_err(), "no Apify token");

        let unlinked = app
            .unlink_leads(&id, std::slice::from_ref(&lead))
            .await
            .unwrap();
        assert_eq!(unlinked, 1);
        assert!(app.remove_company(&id).await.unwrap());
        assert!(app.company(&id).await.is_err());
        assert!(app.lead_companies(&lead).await.unwrap().is_empty());
    }
}
