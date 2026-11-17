//! The org's leads (on the list or archived) and blacklist on the API (api/src/leads.rs), and
//! the candidates a run orders
//! (api/src/collection.rs): read into the desktop's own types, which the window, MCP and the
//! extension keep receiving as before. The API's extra fields (a lead's `ownerId`) are left out
//! by reading them into these types, and its blacklist is the desktop's blocklist.
//!
//! A request takes at most [`MAX_ENTRIES`] profiles, so longer lists go in several, one after
//! the other, their answers put together: 1,200 pasted profiles are three requests.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::blocklist::Blocked;
use crate::models::leads::{Lead, Seen};
use crate::priority::Candidate;
use crate::profile::Cost;
use crate::remote::{Remote, query};
use crate::search::Page;
use crate::state::{Added, BlockedAdded, Error};
use xsocial_core::leads::entries;

/// The most profiles one request adds, blacklists or removes (api/src/leads.rs, `MAX_ENTRIES`).
pub const MAX_ENTRIES: usize = 500;

#[derive(Deserialize)]
struct Leads {
    leads: Vec<Lead>,
}

#[derive(Deserialize)]
struct Found {
    lead: Option<Lead>,
}

/// What adding answered: the API's blacklist is the desktop's blocklist.
#[derive(Deserialize)]
struct LeadsAdded {
    leads: Vec<Lead>,
    rejected: Vec<String>,
    blacklisted: Vec<String>,
}

#[derive(Deserialize)]
struct Assigned {
    assigned: usize,
}

#[derive(Deserialize)]
struct Blacklist {
    blacklisted: Vec<Blocked>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Blacklisted {
    blacklisted: Vec<Blocked>,
    rejected: Vec<String>,
    removed_leads: usize,
}

#[derive(Deserialize)]
struct Candidates {
    leads: Vec<Candidate>,
}

impl Remote {
    /// Every lead on the list, oldest first.
    pub async fn leads(&self) -> Result<Vec<Lead>, Error> {
        let all: Leads = self.get("/leads/all").await?;
        Ok(all.leads)
    }

    /// The lead with the profile `url`, in any form, on the list or archived (its `archived_at`
    /// set); `None` if none.
    pub async fn find_lead(&self, url: &str) -> Result<Option<Lead>, Error> {
        let path = query("/leads/find", &[("profile", Some(url.to_string()))]);
        let found: Found = self.get(&path).await?;
        Ok(found.lead)
    }

    /// One lead, on the list or not; `None` for an id the org has none of.
    pub async fn lead(&self, id: &str) -> Result<Option<Lead>, Error> {
        self.maybe(&format!("/leads/{}", segment(id))).await
    }

    /// What checking one lead cost, ever, summed by the API from its own checks; `None` for an
    /// id the org has none of.
    pub async fn lead_cost(&self, id: &str) -> Result<Option<Cost>, Error> {
        self.maybe(&format!("/leads/{}/cost", segment(id))).await
    }

    /// Adds every profile in `text` (one per line, or separated by spaces or commas), with what
    /// their pages showed (`seen`), [`MAX_ENTRIES`] at a time. A profile already on the list
    /// comes back as it is; a blacklisted one comes back as blocked.
    pub async fn add_leads(&self, text: &str, seen: &[Seen]) -> Result<Added, Error> {
        let mut added = Added {
            leads: Vec::new(),
            rejected: Vec::new(),
            blocked: Vec::new(),
        };
        let all: Vec<&str> = entries(text).collect();
        for chunk in all.chunks(MAX_ENTRIES) {
            let body = json!({ "text": chunk.join("\n"), "details": seen });
            let answer: LeadsAdded = self.post("/leads", body).await?;
            added.leads.extend(answer.leads);
            added.rejected.extend(answer.rejected);
            added.blocked.extend(answer.blacklisted);
        }
        Ok(added)
    }

    /// Deletes the leads `names`, on the list or archived, each an id or a profile in any form,
    /// [`MAX_ENTRIES`] at a time; how many there were. A member removes only their own leads; an
    /// admin, anyone's.
    pub async fn remove_leads(&self, names: &[String]) -> Result<usize, Error> {
        self.change_leads("remove", names).await
    }

    /// Archives the leads on the list `names`, named as [`Self::remove_leads`] names them: out
    /// of runs and the review until unarchived; how many were on the list.
    pub async fn archive_leads(&self, names: &[String]) -> Result<usize, Error> {
        self.change_leads("archive", names).await
    }

    /// Puts the archived leads `names` back on the list; how many were archived.
    pub async fn unarchive_leads(&self, names: &[String]) -> Result<usize, Error> {
        self.change_leads("unarchive", names).await
    }

    /// Does `action` (`remove`, `archive` or `unarchive`) to the leads `names`, [`MAX_ENTRIES`]
    /// a request, adding up the count each answers under its action's name: 1,200 leads → three
    /// requests answering `{ "archived": 500 }`, `{ "archived": 500 }`, `{ "archived": 180 }`
    /// → 1,180.
    async fn change_leads(&self, action: &str, names: &[String]) -> Result<usize, Error> {
        let mut changed = 0;
        for chunk in names.chunks(MAX_ENTRIES) {
            let answer: HashMap<String, usize> = self
                .post(&format!("/leads/{action}"), json!({ "leads": chunk }))
                .await?;
            changed += answer.values().sum::<usize>();
        }
        Ok(changed)
    }

    /// A page of the archived leads, oldest added first, holding every word of `search` (none
    /// for all of them): up to `limit` (1 to 100), from the lead `from` on.
    pub async fn archived_leads(
        &self,
        search: Option<&str>,
        from: Option<&str>,
        limit: u32,
    ) -> Result<Page, Error> {
        let path = query(
            "/leads",
            &[
                ("archived", Some("true".to_string())),
                ("search", search.map(str::to_string)),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// Gives the leads `names`, each an id or a profile in any form, to the member `owner`,
    /// [`MAX_ENTRIES`] at a time, as an admin; how many changed hands (one theirs already, or off
    /// the list, does not).
    pub async fn assign_leads(&self, names: &[String], owner: &str) -> Result<usize, Error> {
        let mut assigned = 0;
        for chunk in names.chunks(MAX_ENTRIES) {
            let answer: Assigned = self
                .put("/leads/owner", json!({ "leads": chunk, "owner": owner }))
                .await?;
            assigned += answer.assigned;
        }
        Ok(assigned)
    }

    /// The profiles never to add as leads, the latest first.
    pub async fn blocklist(&self) -> Result<Vec<Blocked>, Error> {
        let list: Blacklist = self.get("/blacklist").await?;
        Ok(list.blacklisted)
    }

    /// Blocks every profile in `text`, [`MAX_ENTRIES`] at a time; one that is a lead now comes
    /// off the list, whoever it belongs to.
    pub async fn block(&self, text: &str) -> Result<BlockedAdded, Error> {
        let mut result = BlockedAdded {
            blocked: Vec::new(),
            rejected: Vec::new(),
            removed_leads: 0,
        };
        let all: Vec<&str> = entries(text).collect();
        for chunk in all.chunks(MAX_ENTRIES) {
            let answer: Blacklisted = self
                .post("/blacklist", json!({ "text": chunk.join("\n") }))
                .await?;
            result.blocked.extend(answer.blacklisted);
            result.rejected.extend(answer.rejected);
            result.removed_leads += answer.removed_leads;
        }
        Ok(result)
    }

    /// Takes `profile`, in any form, off the blocklist; false when it was not on it.
    pub async fn unblock(&self, profile: &str) -> Result<bool, Error> {
        let path = query("/blacklist", &[("profile", Some(profile.to_string()))]);
        self.removed(&path).await
    }

    /// The leads on the list as a run orders them: what is known of each one's posts.
    pub async fn candidates(&self) -> Result<Vec<Candidate>, Error> {
        let candidates: Candidates = self.get("/runs/candidates").await?;
        Ok(candidates.leads)
    }
}
