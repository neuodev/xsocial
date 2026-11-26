//! The people we monitor, one per LinkedIn profile.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
// The one form a profile is stored in, shared with the API (packages/core).
pub use xsocial_core::leads::canonical_url;
// A lead's stage, shared with the API (packages/core).
pub use xsocial_core::stages::stage::Stage;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub id: String,
    /// The member who owns it, by their user id: whose review its activities go to and whose
    /// desktop writes its proposals. Its adder, or the member the org gives new leads to, until
    /// an admin gives it to another.
    pub owner_id: String,
    /// Always canonical: see [`canonical_url`].
    pub linkedin_url: String,
    /// Null until the page they were added from, or a scrape, names them.
    pub name: Option<String>,
    /// Their profile picture on LinkedIn's servers, as the latest scrape (or the page they were
    /// added from) found it. The link expires after a few weeks, so it may already be dead.
    pub picture_url: Option<String>,
    /// What they do, as the page they were added from showed it: "SR HR at Estarta Solutions".
    pub headline: Option<String>,
    /// Where they are, as that page showed it: "Cairo, Egypt".
    pub location: Option<String>,
    pub created_at: i64,
    pub removed_at: Option<i64>,
    /// When its owner archived it: off the list, out of runs and their review, listed under
    /// Archived until unarchived. `None` while on the list.
    pub archived_at: Option<i64>,
    /// The org's lead tags it has (models/tagging.rs), by id, in no order; none from an API
    /// that tags no leads yet.
    #[serde(default)]
    pub tag_ids: Vec<String>,
    /// The org's company tags on the companies it works at, by id, each once, in no order: a
    /// lead at Neuodev (Hiring, Customer) and Globex (Hiring) has Hiring and Customer. None from
    /// an API that gives leads no company tags yet.
    #[serde(default)]
    pub company_tag_ids: Vec<String>,
    /// Its stage in the cycle from the first comment to a customer (docs/warm.md), as the API
    /// decided it; `None` until first decided, and from an API that gives leads no stage yet.
    #[serde(default)]
    pub stage: Option<Stage>,
}

/// One profile's [`Details`], as `add_leads` takes them alongside its list of profiles: the
/// profile in any form [`canonical_url`] accepts, then what its page shows. Flat rather than
/// nesting `Details`, which serde cannot combine with `deny_unknown_fields`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Seen {
    /// The LinkedIn profile, as in `profiles`.
    pub profile: String,
    pub name: Option<String>,
    /// What they do: "SR HR at Estarta Solutions".
    pub headline: Option<String>,
    /// Where they are: "Cairo, Egypt".
    pub location: Option<String>,
    /// Their profile picture's address on LinkedIn's servers.
    pub picture_url: Option<String>,
}

/// A lead as the analytics count it (src/analytics/leads.rs): when it was added and removed, and
/// what happened with it since a moment, `since`:
///
/// - `active`: it posted or commented on LinkedIn, as far as the runs collected (when it did so,
///   or when it was collected for an activity with no time);
/// - `engaged`: the user reacted to, reposted or commented on one of its activities (a reaction
///   taken back does not count);
/// - `commented`: the user commented on one of its activities;
/// - `responded`: the lead itself liked or replied to one of those comments, told by the profile
///   the notification links, or by the name when it links none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub added_at: i64,
    pub removed_at: Option<i64>,
    pub active: bool,
    pub engaged: bool,
    pub commented: bool,
    pub responded: bool,
}
