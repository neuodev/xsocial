//! An org's leads and its blacklist (routes.rs): listing, finding, adding and removing leads,
//! and putting profiles on the blacklist and taking them off (docs/cloud.md, §2). Every route
//! enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! Whoever adds a lead owns it; a member removes their own leads, an admin anyone's. Any member
//! may blacklist a profile, which takes it off the list of leads whoever owns it.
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
use xsocial_core::leads::{canonical_url, entries};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::blacklist::Blacklisted;
use crate::models::leads::{Details, Lead, MAX_WORDS, NewLead};
use crate::models::members::Role;
use crate::orgs::{self, Entered};
use crate::random;

/// The most profiles one request adds, blacklists or removes: a long pasted list goes in parts.
const MAX_ENTRIES: usize = 500;

/// A page's size when none is asked for, and the largest one asked for that is taken.
const DEFAULT_PAGE: usize = 50;
const MAX_PAGE: usize = 100;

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

/// `POST /v1/orgs/<org>/leads/remove`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToRemove {
    /// Each a lead's id, or its profile in any form.
    leads: Vec<String>,
}

/// `POST /v1/orgs/<org>/blacklist`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToBlacklist {
    text: String,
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
struct BlacklistView {
    blacklisted: Vec<Blacklisted>,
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

/// `GET /v1/orgs/<org>/leads?search=&from=&limit=`: a page of the leads on the list, oldest
/// first, holding every word of `search` in their name, headline, location or profile, from the
/// lead `from` on (the previous page's `next`), `limit` (1 to 100, 50 by default) at most.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let search = http::query(request, "search")?;
    let words: Vec<String> = search
        .as_deref()
        .unwrap_or("")
        .to_lowercase()
        .split_whitespace()
        .take(MAX_WORDS)
        .map(str::to_string)
        .collect();
    let from = http::query(request, "from")?;
    let limit = page_size(http::query(request, "limit")?.as_deref())?;

    let page = call
        .db
        .leads()
        .page(org, &words, from.as_deref(), limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/leads/find?profile=`: the lead on the list with this profile, in any
/// form, or null.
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

/// `POST /v1/orgs/<org>/leads`: adds the profiles in `text` as the user's leads, but those
/// blacklisted, and fills in what the pages they came from showed of them (`details`). One on
/// the list already stays whoever's it is; one removed comes back.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NewLeads = http::body(request).await?;
    let given = parse(&body.text)?;

    let urls: Vec<String> = given.profiles.iter().map(|(_, url)| url.clone()).collect();
    let blacklisted_urls = call.db.blacklist().blacklisted_of(org, &urls).await?;
    let mut new = Vec::new();
    let mut blacklisted = Vec::new();
    for (entry, url) in given.profiles {
        if blacklisted_urls.contains(&url) {
            blacklisted.push(entry);
        } else if !new.iter().any(|lead: &NewLead| lead.url == url) {
            new.push(NewLead {
                id: random::id()?,
                url,
            });
        }
    }

    let db = call.db.leads();
    let mut leads = db.add_all(org, &entered.user, &new, call.now).await?;
    let seen = details(&body.details, &leads);
    if !seen.is_empty() {
        db.remember_all(org, &seen, call.now).await?;
        let ids: Vec<String> = leads.iter().map(|lead| lead.id.clone()).collect();
        leads = db.all_of(org, &ids).await?;
    }

    Ok(http::json(
        200,
        &Added {
            leads,
            rejected: given.rejected,
            blacklisted,
        },
    )?)
}

/// `POST /v1/orgs/<org>/leads/remove`: takes leads off the list, each named by its id or its
/// profile; a member only their own, an admin anyone's. How many were on it.
pub async fn remove(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: ToRemove = http::body(request).await?;
    if body.leads.len() > MAX_ENTRIES {
        return Err(too_many());
    }

    // A profile in any form names its lead; anything else is taken as an id.
    let (mut ids, mut urls) = (Vec::new(), Vec::new());
    for lead in body.leads {
        match canonical_url(&lead) {
            Some(url) => urls.push(url),
            None => ids.push(lead),
        }
    }
    let removed = call
        .db
        .leads()
        .remove(org, &ids, &urls, owner_unless_admin(&entered), call.now)
        .await?;
    Ok(http::json(200, &Removed { removed })?)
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
    let urls: Vec<String> = new.into_iter().map(|listed| listed.url).collect();
    let removed_leads = call
        .db
        .leads()
        .remove(org, &[], &urls, None, call.now)
        .await?;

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

/// Whose leads the user may remove: their own, or as an admin, anyone's (`None`).
fn owner_unless_admin(entered: &Entered) -> Option<&str> {
    match entered.role {
        Role::Admin => None,
        Role::Member => Some(&entered.user),
    }
}

/// A page's size from `limit`: 50 when not given, else 1 to 100, or a 400.
fn page_size(limit: Option<&str>) -> Result<usize, Refusal> {
    let Some(limit) = limit else {
        return Ok(DEFAULT_PAGE);
    };
    limit
        .parse::<usize>()
        .ok()
        .filter(|size| (1..=MAX_PAGE).contains(size))
        .ok_or_else(|| Refusal::bad_request(format!("A page holds 1 to {MAX_PAGE} leads.")))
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

    #[test]
    fn takes_a_page_of_1_to_100() {
        assert_eq!(page_size(None).unwrap(), 50);
        assert_eq!(page_size(Some("100")).unwrap(), 100);
        for limit in ["0", "101", "-1", "ten"] {
            assert_eq!(page_size(Some(limit)).unwrap_err().status, 400, "{limit}");
        }
    }
}
