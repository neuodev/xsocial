//! An org's leads and its blacklist (routes.rs): listing, finding, adding and removing leads,
//! and putting profiles on the blacklist and taking them off (docs/cloud.md, §2). Every route
//! enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! A new lead goes to the member the org's settings name for new leads (`defaultOwnerId`), or,
//! with none (or one no longer in the org), to whoever adds it. Its owner is whose review queue
//! its activities go to and whose desktop writes its proposals; an admin reassigns leads, one or
//! many at once (`PUT …/leads/owner`). A member archives, unarchives and removes (deletes) their
//! own leads, an admin anyone's: an archived lead is off the list, out of runs and the review,
//! listed apart (`?archived=true`) until unarchived. Any member may blacklist a profile, which
//! takes it off the list of leads whoever owns it.
//!
//! ```json
//! POST /v1/orgs/<org>/leads   { "text": "linkedin.com/in/jane-doe, not-a-profile" }
//! 200                         { "leads": [{ "id": "…", "ownerId": "…",
//!                                           "linkedinUrl": "https://www.linkedin.com/in/jane-doe",
//!                                           … }],
//!                               "rejected": ["not-a-profile"], "blacklisted": [] }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::ids::LeadId;
use xsocial_core::leads::{canonical_url, entries};
use xsocial_core::stages::stage::Stage;

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{parse_lead_id, parse_org_id};
use crate::models::blacklist::Blacklisted;
use crate::models::leads::{Assignment, Details, Lead, LeadQuery, Named, NewLead};
use crate::models::members::Role;
use crate::models::stages::relationship::LeadSelection;
use crate::orgs::{self, Entered};
use crate::random;
use crate::stages::refresh::{LeadsToRefresh, decide_undecided_stages, refresh_stages};

/// The most profiles one request adds, blacklists or removes: a long pasted list goes in parts.
const MAX_ENTRIES: usize = 500;

/// `POST /v1/orgs/<org>/leads`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLeads {
    /// Profiles, one per line or separated by spaces or commas.
    text: String,
    /// What the pages they were added from show of them (the Chrome extension sends it).
    #[serde(default)]
    details: Vec<Seen>,
}

/// What a page showed of a profile.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Seen {
    profile: String,
    name: Option<String>,
    headline: Option<String>,
    location: Option<String>,
    picture_url: Option<String>,
}

/// `POST /v1/orgs/<org>/leads/remove`, `…/archive` and `…/unarchive`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToChange {
    /// Each a lead's id, or its profile in any form.
    leads: Vec<String>,
}

/// `POST /v1/orgs/<org>/blacklist`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToBlacklist {
    text: String,
}

/// `PUT /v1/orgs/<org>/leads/owner`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToAssign {
    /// Each a lead's id, or its profile in any form.
    leads: Vec<String>,
    /// The member they go to.
    owner: String,
}

#[derive(Serialize)]
struct Assigned {
    assigned: usize,
}

/// What adding did: the leads on the list now, in the order given; what was not a profile; and
/// the profiles not added for being blacklisted, each as given.
#[derive(Serialize)]
struct Added {
    leads: Vec<Lead>,
    rejected: Vec<String>,
    blacklisted: Vec<String>,
}

#[derive(Serialize)]
struct Found {
    lead: Option<Lead>,
}

#[derive(Serialize)]
struct Removed {
    removed: usize,
}

#[derive(Serialize)]
struct Archived {
    archived: usize,
}

#[derive(Serialize)]
struct Unarchived {
    unarchived: usize,
}

#[derive(Serialize)]
struct BlacklistView {
    blacklisted: Vec<Blacklisted>,
}

/// Every lead on the list (`GET /leads/all`).
#[derive(Serialize)]
struct Everyone {
    leads: Vec<Lead>,
}

/// What blacklisting did: the profiles blacklisted, what was not a profile, and how many leads
/// it took off the list.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlacklistAdded {
    blacklisted: Vec<Blacklisted>,
    rejected: Vec<String>,
    removed_leads: usize,
}

/// `GET /v1/orgs/<org>/leads?archived=&search=&stages=&from=&limit=`: a page of the leads on the
/// list (or, `archived=true`, of those archived), oldest first, holding every word of `search` in
/// their name, headline, location or profile, in one of `stages` (`warm,warming`; any when left
/// out), from the lead `from` on (the previous page's `next`), `limit` (1 to 100, 50 by default)
/// at most.
pub async fn list_leads(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let archived = read_archived_query(request)?;
    let search_words = http::words(request, "search")?;
    let stages = read_stages_query(request)?;
    // A lead never decided would be left out of any stage asked for: decided first.
    decide_undecided_stages(call.db, &parse_org_id(org)?, call.now).await?;
    let page_asked = http::page(request)?;

    let lead_query = LeadQuery {
        archived,
        words: &search_words,
        stages: &stages,
        from: page_asked.from.as_deref(),
        limit: page_asked.limit,
    };
    let lead_page = call.db.leads().list_leads(org, &lead_query).await?;
    Ok(http::json(200, &lead_page)?)
}

/// Reads the stages `?stages=` asks the leads to be in, comma-separated: `warm,warming` → [warm,
/// warming]; none when it isn't there; a 400 for a text that is no stage (`?stages=hot`).
fn read_stages_query(request: &Request) -> Result<Vec<Stage>, Refusal> {
    let Some(stages_text) = http::query(request, "stages")? else {
        return Ok(Vec::new());
    };
    stages_text
        .split(',')
        .map(str::trim)
        .filter(|stage_text| !stage_text.is_empty())
        .map(|stage_text| {
            Stage::ALL
                .into_iter()
                .find(|stage| stage.as_str() == stage_text)
                .ok_or_else(|| {
                    Refusal::bad_request(format!("\"{stage_text}\" is no stage of a lead."))
                })
        })
        .collect()
}

/// Reads whether `?archived=` asks for the archived leads: `true`, or `false` (the default) for
/// those on the list; a 400 for any other text (`?archived=yes`).
fn read_archived_query(request: &Request) -> Result<bool, Refusal> {
    match http::query(request, "archived")?.as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(Refusal::bad_request("`archived` is true or false.")),
    }
}

/// `GET /v1/orgs/<org>/leads/all`: every lead on the list, oldest first, each with its stage
/// (those never decided decided first, stages/refresh.rs), for the desktop to search, rank,
/// filter and count itself.
pub async fn list_every_lead(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    decide_undecided_stages(call.db, &parse_org_id(org)?, call.now).await?;
    let leads = call.db.leads().all(org).await?;
    Ok(http::json(200, &Everyone { leads })?)
}

/// `GET /v1/orgs/<org>/leads/find?profile=`: the lead with this profile, in any form, on the
/// list or archived (its `archivedAt` set), or null.
pub async fn find(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let profile = http::query(request, "profile")?
        .ok_or_else(|| Refusal::bad_request("Say which profile to find."))?;
    let lead = match canonical_url(&profile) {
        Some(url) => call.db.leads().find(org, &url).await?,
        None => None,
    };
    Ok(http::json(200, &Found { lead })?)
}

/// `GET /v1/orgs/<org>/leads/<id>`: one lead, on the list or removed.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let lead = call
        .db
        .leads()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &lead)?)
}

/// `POST /v1/orgs/<org>/leads`: adds the profiles in `text` as leads, and answers them.
///
/// - The new leads go to the org's default owner, or to the user ([`choose_new_lead_owner`]).
/// - Blacklisted profiles are left out, and answered apart.
/// - What the pages they came from showed of them (`details`) is filled in.
/// - A lead already on the list stays with whoever owns it. A removed lead comes back, with
///   the owner it had.
/// - Each added lead's stage is decided before the answer, so it shows as the list will.
pub async fn add_leads(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let new_leads_asked: NewLeads = http::body(request).await?;
    let pasted = parse(&new_leads_asked.text)?;

    // Each profile is either blacklisted, or a new lead to add, once however often it was
    // pasted.
    let profile_urls: Vec<String> = pasted.profiles.iter().map(|(_, url)| url.clone()).collect();
    let blacklisted_urls = call
        .db
        .blacklist()
        .blacklisted_of(org, &profile_urls)
        .await?;
    let mut new_leads = Vec::new();
    let mut blacklisted_entries = Vec::new();
    for (entry, url) in pasted.profiles {
        if blacklisted_urls.contains(&url) {
            blacklisted_entries.push(entry);
        } else if !new_leads.iter().any(|lead: &NewLead| lead.url == url) {
            new_leads.push(NewLead {
                id: random::id()?,
                url,
            });
        }
    }

    let owner_id = choose_new_lead_owner(call, org, &entered).await?;
    let leads_table = call.db.leads();
    let added_leads = leads_table
        .add_all(org, &owner_id, &new_leads, call.now)
        .await?;
    // What the pages showed of the leads is saved.
    let seen_details = details(&new_leads_asked.details, &added_leads);
    if !seen_details.is_empty() {
        leads_table
            .remember_all(org, &seen_details, call.now)
            .await?;
    }
    // Their first stages decided, then the leads read again to include them and the details.
    let added_ids: Vec<String> = added_leads.iter().map(|lead| lead.id.clone()).collect();
    let added_lead_ids = added_ids
        .iter()
        .map(|id| parse_lead_id(id))
        .collect::<worker::Result<Vec<LeadId>>>()?;
    let leads_to_refresh = LeadsToRefresh {
        org: &parse_org_id(org)?,
        selection: LeadSelection::Picked(&added_lead_ids),
    };
    refresh_stages(call.db, &leads_to_refresh, call.now).await?;
    let added_leads = leads_table.all_of(org, &added_ids).await?;

    Ok(http::json(
        200,
        &Added {
            leads: added_leads,
            rejected: pasted.rejected,
            blacklisted: blacklisted_entries,
        },
    )?)
}

/// `POST /v1/orgs/<org>/leads/remove`: deletes leads, on the list or archived, each named by its
/// id or its profile; a member only their own, an admin anyone's. How many there were.
pub async fn remove(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chosen = Chosen::read(org, request, call).await?;
    let removed = call
        .db
        .leads()
        .remove(org, chosen.named(), call.now)
        .await?;
    Ok(http::json(200, &Removed { removed })?)
}

/// `POST /v1/orgs/<org>/leads/archive`: archives leads on the list, named as `remove` names
/// them: off the list, out of runs and their owner's review, listed under `?archived=true`. How
/// many were on the list: one archived already is not counted again.
pub async fn archive(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chosen = Chosen::read(org, request, call).await?;
    let archived = call
        .db
        .leads()
        .archive(org, chosen.named(), call.now)
        .await?;
    Ok(http::json(200, &Archived { archived })?)
}

/// `POST /v1/orgs/<org>/leads/unarchive`: puts archived leads, named as `remove` names them,
/// back on the list, in the next run and their activities back in review. How many were archived.
pub async fn unarchive(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chosen = Chosen::read(org, request, call).await?;
    let unarchived = call
        .db
        .leads()
        .unarchive(org, chosen.named(), call.now)
        .await?;
    Ok(http::json(200, &Unarchived { unarchived })?)
}

/// The leads a request to remove, archive or unarchive names, as the user may change them.
struct Chosen {
    ids: Vec<String>,
    urls: Vec<String>,
    /// Whose leads alone: the user's, or anyone's (`None`) for an admin.
    owner: Option<String>,
}

impl Chosen {
    /// Enters the org and reads the leads the body names: a 400 for more than 500 at once.
    async fn read(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Self, Refusal> {
        let entered = orgs::enter(request, call, org).await?;
        let body: ToChange = http::body(request).await?;
        if body.leads.len() > MAX_ENTRIES {
            return Err(too_many());
        }
        let (ids, urls) = named(body.leads);
        Ok(Chosen {
            ids,
            urls,
            owner: owner_unless_admin(&entered).map(str::to_string),
        })
    }

    /// Them, as the model takes them, borrowed.
    fn named(&self) -> Named<'_> {
        Named {
            ids: &self.ids,
            urls: &self.urls,
            owner: self.owner.as_deref(),
        }
    }
}

/// `PUT /v1/orgs/<org>/leads/owner`: gives leads, each named by its id or its profile, to the
/// member `owner`, for the org's admins; their activities, the review of them and the writing of
/// their proposals go with them, and the previous owner's waiting engagements on them are
/// cancelled (models/leads.rs, `assign_leads_to_member`). How many changed hands: a lead off the
/// list, or the member's already, does not. A 400 for an owner who is no member of the org, or
/// more than 500 leads.
pub async fn assign_leads(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    if entered.role != Role::Admin {
        return Err(Refusal::new(403, "Only an org's admins can do this."));
    }
    let leads_to_assign: ToAssign = http::body(request).await?;
    if leads_to_assign.leads.len() > MAX_ENTRIES {
        return Err(too_many());
    }
    let new_owner = leads_to_assign.owner.as_str();
    if call.db.members().role(org, new_owner).await?.is_none() {
        return Err(Refusal::bad_request(
            "Leads can only go to a member of this org.",
        ));
    }
    let (lead_ids, lead_urls) = named(leads_to_assign.leads);
    let assignment = Assignment {
        ids: &lead_ids,
        urls: &lead_urls,
        owner: new_owner,
    };
    let assigned_count = call
        .db
        .leads()
        .assign_leads_to_member(org, &assignment, call.now)
        .await?;
    Ok(http::json(
        200,
        &Assigned {
            assigned: assigned_count,
        },
    )?)
}

/// `GET /v1/orgs/<org>/blacklist`: the blacklisted profiles, the latest first.
pub async fn blacklist(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let blacklisted = call.db.blacklist().list(org).await?;
    Ok(http::json(200, &BlacklistView { blacklisted })?)
}

/// `POST /v1/orgs/<org>/blacklist`: blacklists the profiles in `text`, and takes them off the
/// list of leads, whoever owns them.
pub async fn add_to_blacklist(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: ToBlacklist = http::body(request).await?;
    let given = parse(&body.text)?;

    let mut new: Vec<NewLead> = Vec::new();
    for (_, url) in given.profiles {
        if !new.iter().any(|listed| listed.url == url) {
            new.push(NewLead {
                id: random::id()?,
                url,
            });
        }
    }
    let blacklisted = call
        .db
        .blacklist()
        .add_all(org, &entered.user, &new, call.now)
        .await?;
    // Blacklisting takes each profile off the list whoever owns it, archived or not.
    let urls: Vec<String> = new.into_iter().map(|listed| listed.url).collect();
    let named = Named {
        ids: &[],
        urls: &urls,
        owner: None,
    };
    let removed_leads = call.db.leads().remove(org, named, call.now).await?;

    Ok(http::json(
        200,
        &BlacklistAdded {
            blacklisted,
            rejected: given.rejected,
            removed_leads,
        },
    )?)
}

/// `DELETE /v1/orgs/<org>/blacklist?profile=`: takes a profile off the blacklist; a 404 if it
/// wasn't on it.
pub async fn remove_from_blacklist(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let profile = http::query(request, "profile")?
        .ok_or_else(|| Refusal::bad_request("Say which profile to take off the blacklist."))?;
    let url = canonical_url(&profile).ok_or_else(Refusal::not_found)?;
    if !call.db.blacklist().remove(org, &url).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

// --- What the actions share -----------------------------------------------------------------

/// A pasted list, read: each profile as given with its canonical form, and what was no profile.
#[derive(Debug)]
struct Given {
    profiles: Vec<(String, String)>,
    rejected: Vec<String>,
}

/// The entries of `text` (packages/core, leads::entries), each a profile or not; a 400 past
/// [`MAX_ENTRIES`].
fn parse(text: &str) -> Result<Given, Refusal> {
    let mut given = Given {
        profiles: Vec::new(),
        rejected: Vec::new(),
    };
    for entry in entries(text) {
        match canonical_url(entry) {
            Some(url) => given.profiles.push((entry.to_string(), url)),
            None => given.rejected.push(entry.to_string()),
        }
    }
    if given.profiles.len() + given.rejected.len() > MAX_ENTRIES {
        return Err(too_many());
    }
    Ok(given)
}

fn too_many() -> Refusal {
    Refusal::bad_request(format!(
        "At most {MAX_ENTRIES} profiles at a time: send the rest after."
    ))
}

/// What the pages showed of the leads just added, each cleaned: a profile not among them is
/// left out, and a blank value is none.
fn details(seen: &[Seen], added: &[Lead]) -> Vec<Details> {
    let clean = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    seen.iter()
        .filter_map(|seen| {
            let url = canonical_url(&seen.profile)?;
            added
                .iter()
                .any(|lead| lead.linkedin_url == url)
                .then(|| Details {
                    url,
                    name: clean(&seen.name),
                    headline: clean(&seen.headline),
                    location: clean(&seen.location),
                    picture_url: clean(&seen.picture_url),
                })
        })
        .collect()
}

/// The leads `leads` name, as ids and as canonical profiles: a profile in any form names its
/// lead; anything else is taken as an id. `["linkedin.com/in/Jane", "a1b2"]` →
/// `(["a1b2"], ["https://www.linkedin.com/in/jane"])`. A company's links name its leads alike
/// (companies.rs).
pub(crate) fn named(leads: Vec<String>) -> (Vec<String>, Vec<String>) {
    let (mut ids, mut urls) = (Vec::new(), Vec::new());
    for lead in leads {
        match canonical_url(&lead) {
            Some(url) => urls.push(url),
            None => ids.push(lead),
        }
    }
    (ids, urls)
}

/// Chooses who the leads the user adds go to.
///
/// They go to the member the org's settings name for new leads, while that member is still in
/// the org. Otherwise they go to the user who adds them.
async fn choose_new_lead_owner(
    call: &Call<'_>,
    org: &str,
    entered: &Entered,
) -> Result<String, Refusal> {
    let default_owner = call
        .db
        .settings()
        .read_org(&parse_org_id(org)?)
        .await?
        .default_owner_id;
    if let Some(owner_id) = default_owner
        && call.db.members().role(org, &owner_id).await?.is_some()
    {
        return Ok(owner_id);
    }
    Ok(entered.user.clone())
}

/// Whose leads the user may remove: their own, or as an admin, anyone's (`None`).
fn owner_unless_admin(entered: &Entered) -> Option<&str> {
    match entered.role {
        Role::Admin => None,
        Role::Member => Some(&entered.user),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_pasted_list_into_profiles_and_the_rest() {
        let given =
            parse("linkedin.com/in/Jane-Doe, jane\nhttps://www.linkedin.com/in/omar").unwrap();

        assert_eq!(
            given.profiles,
            [
                (
                    "linkedin.com/in/Jane-Doe".to_string(),
                    "https://www.linkedin.com/in/jane-doe".to_string()
                ),
                (
                    "https://www.linkedin.com/in/omar".to_string(),
                    "https://www.linkedin.com/in/omar".to_string()
                ),
            ]
        );
        assert_eq!(given.rejected, ["jane"]);
    }

    #[test]
    fn refuses_more_than_500_entries_at_once() {
        assert!(parse(&"x ".repeat(MAX_ENTRIES)).is_ok());
        assert_eq!(
            parse(&"x ".repeat(MAX_ENTRIES + 1)).unwrap_err().status,
            400
        );
    }
}
