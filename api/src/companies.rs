//! An org's companies (routes.rs): listing, finding, adding, filling in, assigning and removing
//! them, and linking the leads who work at each, from either side (docs/cloud.md, §2). Any
//! member may do each, as Linear lets anyone assign and file; every route enters the org first
//! (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! A company is added from its page, in any form, by whoever is on it (the window, the agent,
//! the extension's panel on a company page), assigned at first to them. The desktop then asks
//! HarvestAPI about it and sends back what it told (`PUT …/details`), as `lookedUpAt` is null:
//! the details it read, stored on the company, and the item itself, kept whole in R2 as a
//! scrape's items are ([`raw_key`]), the latest look-up's, read back with `GET …/raw`; and what
//! Apify charged, recorded for the usage chart (models/lookups.rs).
//!
//! ```json
//! PUT  /v1/orgs/<org>/companies/<id>/details  { "details": { "linkedinId": "1035", "name": "Microsoft", … },
//!                                               "raw": { "id": "1035", "universalName": "microsoft", … },
//!                                               "costUsd": 0.004 }
//! 200                                         { "id": "…", "name": "Microsoft", "lookedUpAt": 1767225600000, … }
//! POST /v1/orgs/<org>/companies               { "page": "linkedin.com/company/neuodev/people",
//!                                               "name": "Neuodev", "logoUrl": null }
//! 200                                         { "company": { "id": "…", "linkedinUrl":
//!                                               "https://www.linkedin.com/company/neuodev", …,
//!                                               "lookedUpAt": null, "leadCount": 0 }, "added": true }
//! POST /v1/orgs/<org>/companies/<id>/leads    { "leads": ["linkedin.com/in/jane-doe", "<id>"] }
//! 200                                         { "linked": 2 }
//! ```

use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response};
use xsocial_core::companies::{Details, canonical_url};

use crate::Call;
use crate::http::{self, Refusal};
use crate::leads::named;
use crate::models::companies::{Assigned, Company, Filter, MAX_WORDS, NewCompany};
use crate::models::employees::Named;
use crate::models::lookups::Lookup;
use crate::{orgs, random};

/// The most leads one request links or unlinks.
const MAX_LEADS: usize = 500;

/// `POST /v1/orgs/<org>/companies`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewOne {
    /// Its page, or any of its subpages, in any form.
    page: String,
    /// What the page it was added from shows of it (the extension sends it).
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    logo_url: Option<String>,
}

/// `PUT /v1/orgs/<org>/companies/<id>/details`: what HarvestAPI told, read and as received, and
/// what Apify charged for it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LookedUp {
    /// What the desktop read of the item (packages/core, companies::Details).
    details: Details,
    /// The item, as the actor returned it.
    raw: Value,
    /// What Apify charged for the look-up, in US dollars, recorded for the usage chart
    /// (models/lookups.rs); none recorded when not said.
    #[serde(default)]
    cost_usd: Option<f64>,
}

/// `PUT /v1/orgs/<org>/companies/<id>/assignee`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ToAssign {
    /// The member, or null for no one.
    assignee_id: Option<String>,
}

/// `POST /v1/orgs/<org>/companies/<id>/leads` and `…/leads/remove`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToLink {
    /// Each a lead's id, or its profile in any form.
    leads: Vec<String>,
}

/// What adding did: the company, and whether it is new (`false`: it was followed already).
#[derive(Serialize)]
struct Added {
    company: Company,
    added: bool,
}

#[derive(Serialize)]
struct Found {
    company: Option<Company>,
}

#[derive(Serialize)]
struct List {
    companies: Vec<Company>,
}

#[derive(Serialize)]
struct Linked {
    linked: usize,
}

#[derive(Serialize)]
struct Unlinked {
    unlinked: usize,
}

/// `GET /v1/orgs/<org>/companies?search=&assignee=&from=&limit=`: a page of the companies, the
/// latest added first, holding every word of `search` in their name, tagline, industries,
/// headquarters, website or page; assigned to the member `assignee` (the user with
/// `assignee=me`), or to no one with `assignee=none`, or anyone's without it; from the company
/// `from` on (the previous page's
/// `next`), `limit` (1 to 100, 50 by default) at most.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;

    // "Acme  Cloud" → ["acme", "cloud"], at most 20 words.
    let search = http::query(request, "search")?;
    let words: Vec<String> = search
        .as_deref()
        .unwrap_or("")
        .to_lowercase()
        .split_whitespace()
        .take(MAX_WORDS)
        .map(str::to_string)
        .collect();

    // No `assignee` → anyone's; "none" → no one's; "me" → the user's; anything else → that
    // member's, as issues' lists read it (issues/rules.rs, `assignee_of`).
    let assignee = http::query(request, "assignee")?;
    let assigned = match assignee.as_deref() {
        None => Assigned::Anyone,
        Some("none") => Assigned::NoOne,
        Some("me") => Assigned::To(&entered.user),
        Some(member) => Assigned::To(member),
    };

    let asked = http::page(request)?;
    let filter = Filter {
        assigned,
        words: &words,
    };
    let page = call
        .db
        .companies()
        .page(org, filter, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/companies/find?profile=`: the company of this page, or any of its
/// subpages, in any form, or null.
pub async fn find(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let profile = http::query(request, "profile")?
        .ok_or_else(|| Refusal::bad_request("Say which company page to find."))?;
    let company = match canonical_url(&profile) {
        Some(url) => call.db.companies().find(org, &url).await?,
        None => None,
    };
    Ok(http::json(200, &Found { company })?)
}

/// `GET /v1/orgs/<org>/companies/<id>`: one company; a 404 for no such company.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let company = call
        .db
        .companies()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &company)?)
}

/// `POST /v1/orgs/<org>/companies`: follows the company of `page`, assigned to the user, and
/// fills in what the page showed of it; one followed already stays as it is, and is answered
/// with `added: false`. A 400 for anything but a company's page.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NewOne = http::body(request).await?;
    let url = canonical_url(&body.page)
        .ok_or_else(|| Refusal::bad_request("That isn't a LinkedIn company page."))?;

    // Followed already, by this page or by its numeric id's: as it is.
    let companies = call.db.companies();
    if let Some(company) = companies.find(org, &url).await? {
        return Ok(http::json(
            200,
            &Added {
                company,
                added: false,
            },
        )?);
    }

    let id = random::id()?;
    let (name, logo_url) = (cleaned(&body.name), cleaned(&body.logo_url));
    let new = NewCompany {
        id: &id,
        url: &url,
        name: name.as_deref(),
        logo_url: logo_url.as_deref(),
    };
    let company = companies
        .add(org, &new, &entered.user, Some(&entered.user), call.now)
        .await?;
    Ok(http::json(
        200,
        &Added {
            company,
            added: true,
        },
    )?)
}

/// `PUT /v1/orgs/<org>/companies/<id>/details`: stores what HarvestAPI told of the company: the
/// item as received in R2, over the last look-up's ([`raw_key`]), then the details the desktop
/// read of it (packages/core, companies::Details) on the company, which it answers; a 404 for no
/// such company, a 400 for a cost below 0. The item goes first, as a scrape's do: cut short
/// before the details land, the desktop sends both again, and the item is only written over.
/// What it cost is recorded last, once the company took the details, as who looked it up.
pub async fn look_up(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: LookedUp = http::body(request).await?;
    if body
        .cost_usd
        .is_some_and(|usd| !usd.is_finite() || usd < 0.0)
    {
        return Err(Refusal::bad_request("A cost is a number, 0 or more."));
    }
    exists(call, org, id).await?;

    // The item whole, as text: `{"id":"1035","universalName":"microsoft",…}`.
    let raw = serde_json::to_string(&body.raw)
        .map_err(|error| Refusal::internal(format!("a company's item: {error}")))?;
    call.files.put(raw_key(org, id), raw).execute().await?;

    let company = call
        .db
        .companies()
        .look_up(org, id, &body.details.cleaned(), call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;

    if let Some(cost_usd) = body.cost_usd {
        let lookup = Lookup {
            id: random::id()?,
            member_id: entered.user,
            linkedin_url: company.linkedin_url.clone(),
            cost_usd,
            created_at: call.now,
        };
        call.db.lookups().add(org, &lookup).await?;
    }
    Ok(http::json(200, &company)?)
}

/// `GET /v1/orgs/<org>/companies/<id>/raw`: the item HarvestAPI returned at the company's last
/// look-up, as received; `null` before its first (or once it is no longer there). A 404 for no
/// such company.
pub async fn raw(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    exists(call, org, id).await?;
    let object = call.files.get(raw_key(org, id)).execute().await?;

    // No object, or one that isn't JSON, is no item: null.
    let text = match object.as_ref().and_then(|object| object.body()) {
        Some(body) => body.text().await?,
        None => String::new(),
    };
    let raw: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok(http::json(200, &raw)?)
}

/// `PUT /v1/orgs/<org>/companies/<id>/assignee`: assigns the company to a member, or to no one
/// (`null`); a 404 for no such company, a 400 for someone who is no member of the org.
pub async fn assign(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: ToAssign = http::body(request).await?;
    if let Some(member) = &body.assignee_id
        && call.db.members().role(org, member).await?.is_none()
    {
        return Err(Refusal::bad_request(
            "A company can only be assigned to a member of this org.",
        ));
    }
    let company = call
        .db
        .companies()
        .assign(org, id, body.assignee_id.as_deref(), call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &company)?)
}

/// `DELETE /v1/orgs/<org>/companies/<id>`: stops following the company, unlinking its leads
/// (who stay leads); a 404 for no such company.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.companies().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    // Its item goes with it; deleting one never looked up deletes nothing.
    call.files.delete(raw_key(org, id)).await?;
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/companies/<id>/leads?from=&limit=`: a page of the leads who work at the
/// company, on the list or archived, in the order they were linked; a 404 for no such company.
pub async fn leads(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    exists(call, org, id).await?;
    let asked = http::page(request)?;
    let page = call
        .db
        .employees()
        .page(org, id, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `POST /v1/orgs/<org>/companies/<id>/leads`: links leads, each named by its id or its profile,
/// to the company; how many were linked anew (one linked already, removed, or no lead is not).
/// A 404 for no such company, a 400 for more than 500 leads.
pub async fn link(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let (ids, urls) = leads_named(request).await?;
    exists(call, org, id).await?;
    let named = Named {
        ids: &ids,
        urls: &urls,
    };
    let linked = call
        .db
        .employees()
        .link(org, id, named, &entered.user, call.now)
        .await?;
    Ok(http::json(200, &Linked { linked })?)
}

/// `POST /v1/orgs/<org>/companies/<id>/leads/remove`: unlinks leads, named as `link` names them,
/// from the company; how many were linked. A 404 for no such company.
pub async fn unlink(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let (ids, urls) = leads_named(request).await?;
    exists(call, org, id).await?;
    let named = Named {
        ids: &ids,
        urls: &urls,
    };
    let unlinked = call.db.employees().unlink(org, id, named).await?;
    Ok(http::json(200, &Unlinked { unlinked })?)
}

/// `GET /v1/orgs/<org>/leads/<id>/companies`: the companies the lead works at, in the order they
/// were linked; none for no such lead.
pub async fn of_lead(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let companies = call.db.companies().of_lead(org, lead).await?;
    Ok(http::json(200, &List { companies })?)
}

// --- What the actions share -----------------------------------------------------------------

/// A 404 unless `org` follows the company `id`.
async fn exists(call: &Call<'_>, org: &str, id: &str) -> Result<(), Refusal> {
    match call.db.companies().get(org, id).await? {
        Some(_) => Ok(()),
        None => Err(Refusal::not_found()),
    }
}

/// The leads a link's body names, as ids and canonical profiles (leads.rs, `named`); a 400 for
/// more than 500.
async fn leads_named(request: &mut Request) -> Result<(Vec<String>, Vec<String>), Refusal> {
    let body: ToLink = http::body(request).await?;
    if body.leads.len() > MAX_LEADS {
        return Err(Refusal::bad_request(format!(
            "At most {MAX_LEADS} leads at a time: send the rest after."
        )));
    }
    Ok(named(body.leads))
}

/// Where in R2 the item of a company's last look-up is: `orgs/<org>/companies/<company>.json`.
pub fn raw_key(org: &str, company: &str) -> String {
    format!("orgs/{org}/companies/{company}.json")
}

/// A text the page showed, trimmed, none when blank: `" Neuodev "` → `"Neuodev"`, `" "` → none.
fn cleaned(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}
