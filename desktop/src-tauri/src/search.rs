//! Searching the list of leads, a page at a time: what `list_leads` answers, for the Leads
//! screen, for Claude and for the Chrome extension's panel. A list of 1,500 leads sent whole is
//! over a megabyte, more than Chrome takes in one message (src/chrome.rs), so the answer is a
//! page of at most [`MAX_LIMIT`].
//!
//! Every filter is optional, and those given must all hold:
//!
//! | filter        | keeps a lead whose…                                                     |
//! | ------------- | ----------------------------------------------------------------------- |
//! | `profiles`    | profile is one of these, in any form ("eg.linkedin.com/in/Jane-Doe/")   |
//! | `search`      | name, headline, location or profile holds every word, whatever the case |
//! | `regex`       | name, headline, location or profile matches the regular expression      |
//! | `tiers`       | tier is one of these: fresh, active, quiet, dormant (src/priority.rs)   |
//! | `importance`  | band within its tier is one of these: high, medium, other               |
//! | `owners`      | owner (the member it is assigned to) is one of these users              |
//! | `leadTags`    | own tags hold any of these lead tags                                    |
//! | `companyTags` | companies' tags (those of the companies it works at) hold any of these  |
//!
//! For example, `search: "recruiter cairo"` keeps "Senior Recruiter" in "Cairo, Egypt",
//! `regex: "(?i)^ahmed"` keeps the leads whose name (or another field) starts with Ahmed,
//! `tiers: ["active", "quiet"], importance: ["high"]` keeps the active and quiet leads with a post
//! of high importance, and `companyTags: [<Hiring's id>, <Customer's id>]` keeps the leads at a
//! company tagged Hiring or Customer.
//!
//! The leads come oldest first, or with `order: "run"` in the order a run checks them
//! ([`select_lead_page`]). [`count_leads_by_tab`] tells how many match in each tier and band, the
//! Leads screen's tabs. `stages: ["warm"]` keeps the leads warm now (docs/warm.md).
//!
//! Pure: the leads, their places in the run's order and the query come in as values, so each
//! filter is a test.

use std::collections::{HashMap, HashSet};

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::leads::{Lead, Stage, canonical_url};
use crate::models::text_enum;
use crate::priority::{Band, Ranked, Tier};

/// How many leads a page holds when the query does not say.
pub const DEFAULT_LIMIT: u32 = 50;

/// The most a page holds: 100 leads are about 80 KB as MCP sends them, far under Chrome's 1 MB.
pub const MAX_LIMIT: u32 = 100;

/// Which leads to list, and which page of them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    /// Only these LinkedIn profiles, in any form ("https://eg.linkedin.com/in/jane-doe/"): which
    /// of the people a page shows are leads.
    pub profiles: Option<Vec<String>>,
    /// Words, each of which must appear in the lead's name, headline, location or profile URL,
    /// whatever the case: "recruiter cairo".
    pub search: Option<String>,
    /// A regular expression (Rust's syntax) matched against the lead's name, headline, location
    /// and profile URL; a lead is kept when any of them matches. Case-sensitive unless it starts
    /// with (?i): "(?i)^ahmed", "fintech|payments".
    pub regex: Option<String>,
    /// Only the leads of any of these tiers, by their latest post: "fresh" (never checked),
    /// "active" (posted in the last 14 days), "quiet" (15 to 60) or "dormant" (longer ago, or
    /// never); every tier when left out or empty.
    #[serde(default)]
    pub tiers: Vec<Tier>,
    /// Only the leads of any of these importances within their tier, by their posts of the last
    /// 60 days as Claude judged them: "high" (one of high importance), "medium" (one of medium,
    /// none of high) or "other"; every one when left out or empty. Fresh and dormant leads are
    /// all "other".
    #[serde(default)]
    pub importance: Vec<Band>,
    /// Only the leads any of these members own (are assigned), by their user ids, as
    /// `list_org_members` names them; every member's when left out or empty.
    #[serde(default)]
    pub owners: Vec<String>,
    /// Only the leads tagged with any of these lead tags, by their ids, as `list_subject_tags`
    /// names them; every lead when left out or empty.
    #[serde(default)]
    pub lead_tags: Vec<String>,
    /// Only the leads working at a company tagged with any of these company tags, by their ids,
    /// as `list_subject_tags` names them; every lead when left out or empty.
    #[serde(default)]
    pub company_tags: Vec<String>,
    /// Only the leads in any of these stages (docs/warm.md): "new", "warming", "warm",
    /// "invited", "connected", "messaged", "converted", "cold" or "abandoned"; every lead when
    /// left out or empty, those never decided too.
    #[serde(default)]
    pub stages: Vec<Stage>,
    /// "added" (the oldest lead first) or "run" (the order a run checks them: by tier, then the
    /// day last checked, importance and ranked tags); "added" when left out.
    pub order: Option<Order>,
    /// Where the page starts: the `next` of the page before, the id of the lead it starts at. The
    /// first page when left out.
    pub cursor: Option<String>,
    /// How many leads a page holds, 1 to 100; 50 when left out.
    pub limit: Option<u32>,
}

/// The order a page lists the matching leads in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The oldest lead on the list first.
    Added,
    /// The lead a run checks first, first (src/priority.rs).
    Run,
}

text_enum!(Order {
    Added => "added",
    Run => "run",
});

/// How many leads match a query's other filters (all but `tiers` and `importance`) in each tier,
/// and in each band of the active and quiet tiers, whose leads have posts to judge: the Leads
/// screen's tabs, each with its count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    /// Every tier together.
    pub all: u32,
    pub fresh: u32,
    pub active: Bands,
    pub quiet: Bands,
    pub dormant: u32,
}

/// One tier's leads, all of them and by band.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Bands {
    pub all: u32,
    pub high: u32,
    pub medium: u32,
    pub other: u32,
}

/// One page of the leads matching a query, oldest first or in run order; also a page of the
/// archived leads, read as the API answers it (remote/leads.rs, `archived_leads`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub leads: Vec<Lead>,
    /// How many leads match, across every page.
    pub total: u32,
    /// The lead the next page starts at, its id, to pass back as `cursor`; `None` after the last.
    pub next: Option<String>,
}

/// The page of `leads` (the list, oldest first) that `query` asks for; or why the query cannot
/// be run, as for a regular expression that does not parse. `ranked` is the leads in the order
/// a run checks them, with their tiers and bands (`priority::rank_candidates`). A limit outside 1 to 100
/// is taken as the nearest of them.
///
/// Paged by a lead rather than an offset: a page starts at the lead `cursor` names, wherever it
/// stands in the order now, so removing leads before it does not shift the next page. A cursor
/// no longer among the matching leads (removed since) gives an empty page.
///
/// For leads a to e matching, a limit of 2: no cursor → a b, next c; cursor c → c d, next e;
/// cursor e → e, no next; cursor z → none, no next.
pub fn select_lead_page(
    leads: Vec<Lead>,
    ranked: &[Ranked],
    query: &Query,
) -> Result<Page, String> {
    let matcher = Matcher::prepare_matcher(query)?;
    let place_by_lead = places(ranked);
    let mut matching_leads: Vec<Lead> = leads
        .into_iter()
        .filter(|lead| matcher.keeps_lead(lead, place_by_lead.get(lead.id.as_str())))
        .collect();
    if query.order == Some(Order::Run) {
        // A lead the order does not know of, added since it was read, comes last.
        matching_leads.sort_by_key(|lead| {
            place_by_lead
                .get(lead.id.as_str())
                .map_or(usize::MAX, |(place, _)| *place)
        });
    }
    let total_count = count(matching_leads.len());
    let page_start = match &query.cursor {
        None => 0,
        Some(cursor) => matching_leads
            .iter()
            .position(|lead| &lead.id == cursor)
            .unwrap_or(matching_leads.len()),
    };
    let page_limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let page_end = page_start.saturating_add(usize::try_from(page_limit).unwrap_or(usize::MAX));
    let next_lead_id = matching_leads.get(page_end).map(|lead| lead.id.clone());
    Ok(Page {
        leads: matching_leads
            .into_iter()
            .skip(page_start)
            .take(page_end - page_start)
            .collect(),
        total: total_count,
        next: next_lead_id,
    })
}

/// How many leads match `query` in each tier and band, its own `tiers` and `importance` left
/// aside (every tab counts under the same search); or why the query cannot be run.
///
/// For leads Jane (active, high), Omar (active, other), Sara (dormant) and a lead the order does
/// not know of yet: `{ all: 4, fresh: 0, active: { all: 2, high: 1, medium: 0, other: 1 },
/// quiet: { all: 0, … }, dormant: 1 }`. The lead not known counts in `all` only.
pub fn count_leads_by_tab(
    leads: &[Lead],
    ranked: &[Ranked],
    query: &Query,
) -> Result<Counts, String> {
    let query_across_tabs = Query {
        tiers: Vec::new(),
        importance: Vec::new(),
        ..query.clone()
    };
    let matcher = Matcher::prepare_matcher(&query_across_tabs)?;
    let place_by_lead = places(ranked);
    let matching_leads: Vec<&Lead> = leads
        .iter()
        .filter(|lead| matcher.keeps_lead(lead, None))
        .collect();
    let matching_standings: Vec<&Ranked> = matching_leads
        .iter()
        .filter_map(|lead| place_by_lead.get(lead.id.as_str()))
        .map(|(_, standing)| *standing)
        .collect();
    // Counts the matching leads of `tier`, and of `band` within it when given.
    let count_in_tier = |tier: Tier, band: Option<Band>| {
        let tier_count = matching_standings
            .iter()
            .filter(|standing| standing.tier == tier)
            .filter(|standing| band.is_none_or(|band| standing.band == band))
            .count();
        count(tier_count)
    };
    // Counts the matching leads of `tier`, all of them and by band.
    let count_tier_bands = |tier: Tier| Bands {
        all: count_in_tier(tier, None),
        high: count_in_tier(tier, Some(Band::High)),
        medium: count_in_tier(tier, Some(Band::Medium)),
        other: count_in_tier(tier, Some(Band::Other)),
    };
    Ok(Counts {
        all: count(matching_leads.len()),
        fresh: count_in_tier(Tier::Fresh, None),
        active: count_tier_bands(Tier::Active),
        quiet: count_tier_bands(Tier::Quiet),
        dormant: count_in_tier(Tier::Dormant, None),
    })
}

// Each lead the order knows of, by its id: its place in the order and its standing.
fn places(ranked: &[Ranked]) -> HashMap<&str, (usize, &Ranked)> {
    ranked
        .iter()
        .enumerate()
        .map(|(place, standing)| (standing.lead_id.as_str(), (place, standing)))
        .collect()
}

/// A query's filters, made ready once rather than for each lead: the profiles canonical, the
/// words lowercased, the regular expression compiled.
struct Matcher {
    profiles: Option<HashSet<String>>,
    words: Vec<String>,
    regex: Option<Regex>,
    tiers: Vec<Tier>,
    bands: Vec<Band>,
    owners: Vec<String>,
    lead_tags: Vec<String>,
    company_tags: Vec<String>,
    stages: Vec<Stage>,
}

impl Matcher {
    // Prepares the matcher of `query`'s filters; why not, for a regular expression that does
    // not parse.
    fn prepare_matcher(query: &Query) -> Result<Self, String> {
        let regex = match &query.regex {
            Some(pattern) => Some(
                Regex::new(pattern)
                    .map_err(|error| format!("not a valid regular expression: {error}"))?,
            ),
            None => None,
        };
        Ok(Self {
            profiles: query.profiles.as_ref().map(|profiles| {
                profiles
                    .iter()
                    .filter_map(|profile| canonical_url(profile))
                    .collect()
            }),
            // No search, no words: an `Option` iterates over its value, or over nothing.
            words: query
                .search
                .iter()
                .flat_map(|search| search.split_whitespace())
                .map(str::to_lowercase)
                .collect(),
            regex,
            tiers: query.tiers.clone(),
            bands: query.importance.clone(),
            owners: query.owners.clone(),
            lead_tags: query.lead_tags.clone(),
            company_tags: query.company_tags.clone(),
            stages: query.stages.clone(),
        })
    }

    // Whether the lead passes every filter given; `place` is its place and standing in the run's
    // order, `None` for a lead the order does not know of, which no tier or band filter keeps.
    fn keeps_lead(&self, lead: &Lead, place: Option<&(usize, &Ranked)>) -> bool {
        let standing = place.map(|(_, standing)| *standing);
        // Its tier and band, none for a lead the order does not know of.
        let is_tier_wanted = allows(
            &self.tiers,
            standing.map(|standing| standing.tier).as_slice(),
        );
        let is_band_wanted = allows(
            &self.bands,
            standing.map(|standing| standing.band).as_slice(),
        );
        // Its owner: ["u1", "u2"] keeps the leads assigned to either member.
        let is_owner_wanted = allows(&self.owners, std::slice::from_ref(&lead.owner_id));
        // Its own tags for the lead tags, its companies' for the company tags.
        let is_lead_tag_wanted = allows(&self.lead_tags, &lead.tag_ids);
        let is_company_tag_wanted = allows(&self.company_tags, &lead.company_tag_ids);
        // Its stage, none for a lead never decided, which no stage filter keeps.
        let is_stage_wanted = allows(&self.stages, lead.stage.as_slice());
        let are_lists_wanted = is_tier_wanted
            && is_band_wanted
            && is_owner_wanted
            && is_lead_tag_wanted
            && is_company_tag_wanted
            && is_stage_wanted;
        if !are_lists_wanted {
            return false;
        }
        let searched_fields = fields(lead);
        let is_profile_wanted = self
            .profiles
            .as_ref()
            .is_none_or(|profiles| profiles.contains(&lead.linkedin_url));
        let has_every_word = self.words.iter().all(|word| {
            searched_fields
                .iter()
                .any(|field| field.to_lowercase().contains(word.as_str()))
        });
        let matches_regex = self
            .regex
            .as_ref()
            .is_none_or(|regex| searched_fields.iter().any(|field| regex.is_match(field)));
        is_profile_wanted && has_every_word && matches_regex
    }
}

// Whether a list filter lets a lead through: when it wants nothing (left out or empty), or when
// any of the values the lead `held` is one it wants.
//
//   wanted [],              held [champion] → true
//   wanted [champion],      held [champion, buyer] → true
//   wanted [champion, ceo], held [buyer] → false
//   wanted [active],        held [] (a tier unknown) → false
fn allows<T: PartialEq>(wanted: &[T], held: &[T]) -> bool {
    wanted.is_empty() || held.iter().any(|value| wanted.contains(value))
}

// The fields searched: the name, headline and location the lead has, and its profile.
fn fields(lead: &Lead) -> Vec<&str> {
    [&lead.name, &lead.headline, &lead.location]
        .into_iter()
        .filter_map(|field| field.as_deref())
        .chain([lead.linkedin_url.as_str()])
        .collect()
}

// A number of leads as the page carries it.
fn count(leads: usize) -> u32 {
    u32::try_from(leads).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lead(slug: &str, name: &str, headline: &str, location: &str) -> Lead {
        Lead {
            id: slug.to_string(),
            owner_id: "omar".to_string(),
            linkedin_url: format!("https://www.linkedin.com/in/{slug}"),
            name: Some(name.to_string()),
            picture_url: None,
            headline: Some(headline.to_string()),
            location: Some(location.to_string()),
            created_at: 1,
            removed_at: None,
            archived_at: None,
            tag_ids: Vec::new(),
            company_tag_ids: Vec::new(),
            stage: None,
        }
    }

    fn list() -> Vec<Lead> {
        vec![
            lead(
                "jane-doe",
                "Jane Doe",
                "Senior Recruiter at Fawry",
                "Cairo, Egypt",
            ),
            lead("ahmed-ali", "Ahmed Ali", "CTO at Volafolio", "Giza, Egypt"),
            lead("omar", "Omar Kamal", "Talent Acquisition", "Dubai, UAE"),
        ]
    }

    // Owned texts from a fixture's: &["champion"] → vec!["champion".to_string()].
    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    fn ids(page: &Page) -> Vec<&str> {
        page.leads.iter().map(|lead| lead.id.as_str()).collect()
    }

    fn query(build: impl FnOnce(&mut Query)) -> Query {
        let mut query = Query::default();
        build(&mut query);
        query
    }

    fn standing(lead_id: &str, tier: Tier, band: Band) -> Ranked {
        Ranked {
            lead_id: lead_id.to_string(),
            tier,
            band,
            checked_at: None,
            posted_at: None,
        }
    }

    // The run's order over list(): Omar (active, high) first, then Jane (active, other), then
    // Ahmed (dormant).
    fn run_order() -> Vec<Ranked> {
        vec![
            standing("omar", Tier::Active, Band::High),
            standing("jane-doe", Tier::Active, Band::Other),
            standing("ahmed-ali", Tier::Dormant, Band::Other),
        ]
    }

    #[test]
    fn keeps_the_leads_of_any_tier_and_band_given() {
        let only = |tiers: &[Tier], importance: &[Band]| {
            let query = query(|query| {
                query.tiers = tiers.to_vec();
                query.importance = importance.to_vec();
            });
            ids(&select_lead_page(list(), &run_order(), &query).unwrap())
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(only(&[Tier::Active], &[]), ["jane-doe", "omar"]);
        assert_eq!(only(&[Tier::Active], &[Band::High]), ["omar"]);
        assert_eq!(only(&[], &[Band::Other]), ["jane-doe", "ahmed-ali"]);
        assert!(only(&[Tier::Fresh], &[]).is_empty());
        // Either of two tiers, or of two bands.
        assert_eq!(only(&[Tier::Fresh, Tier::Dormant], &[]), ["ahmed-ali"]);
        assert_eq!(
            only(&[Tier::Active, Tier::Dormant], &[Band::High, Band::Other]),
            ["jane-doe", "ahmed-ali", "omar"]
        );
    }

    #[test]
    fn a_lead_the_order_does_not_know_of_passes_no_tier() {
        let order = vec![standing("omar", Tier::Active, Band::High)];
        let active = query(|query| query.tiers = vec![Tier::Active]);

        assert_eq!(
            ids(&select_lead_page(list(), &order, &active).unwrap()),
            ["omar"]
        );
    }

    #[test]
    fn lists_the_leads_in_run_order_when_asked() {
        let run = query(|query| query.order = Some(Order::Run));
        // Only Jane is known to the order: the others, added since, come after her, oldest
        // first among themselves.
        let only_jane = [standing("jane-doe", Tier::Active, Band::Other)];

        assert_eq!(
            ids(&select_lead_page(list(), &run_order(), &run).unwrap()),
            ["omar", "jane-doe", "ahmed-ali"]
        );
        assert_eq!(
            ids(&select_lead_page(list(), &only_jane, &run).unwrap()),
            ["jane-doe", "ahmed-ali", "omar"]
        );
        // Oldest first otherwise.
        assert_eq!(
            ids(&select_lead_page(list(), &run_order(), &Query::default()).unwrap()),
            ["jane-doe", "ahmed-ali", "omar"]
        );
    }

    #[test]
    fn counts_each_tab_under_the_search_whatever_its_tier_filter() {
        // In Egypt: Jane (active, other) and Ahmed (dormant); the tier asked for is left aside.
        let egypt = query(|query| {
            query.search = Some("egypt".to_string());
            query.tiers = vec![Tier::Fresh];
        });

        let counted = count_leads_by_tab(&list(), &run_order(), &egypt).unwrap();

        assert_eq!(
            counted,
            Counts {
                all: 2,
                fresh: 0,
                active: Bands {
                    all: 1,
                    high: 0,
                    medium: 0,
                    other: 1,
                },
                quiet: Bands::default(),
                dormant: 1,
            }
        );
    }

    #[test]
    fn counts_a_lead_the_order_does_not_know_of_in_all_only() {
        let order = vec![standing("omar", Tier::Active, Band::High)];

        let counted = count_leads_by_tab(&list(), &order, &Query::default()).unwrap();

        assert_eq!((counted.all, counted.active.all), (3, 1));
    }

    #[test]
    fn lists_every_lead_without_a_filter() {
        let page = select_lead_page(list(), &[], &Query::default()).unwrap();

        assert_eq!(ids(&page), ["jane-doe", "ahmed-ali", "omar"]);
        assert_eq!((page.total, page.next), (3, None));
    }

    #[test]
    fn keeps_only_the_profiles_given_in_any_form() {
        let only = query(|query| {
            query.profiles = Some(vec![
                "https://eg.linkedin.com/in/Jane-Doe/?x=1".to_string(),
                "linkedin.com/in/omar".to_string(),
                "https://www.linkedin.com/in/someone-else".to_string(),
                "https://www.linkedin.com/feed/".to_string(),
            ]);
        });

        assert_eq!(
            ids(&select_lead_page(list(), &[], &only).unwrap()),
            ["jane-doe", "omar"]
        );
    }

    #[test]
    fn keeps_the_leads_holding_every_word_whatever_the_case() {
        let search = |words: &str| {
            let query = query(|query| query.search = Some(words.to_string()));
            select_lead_page(list(), &[], &query).unwrap()
        };

        assert_eq!(ids(&search("recruiter CAIRO")), ["jane-doe"]);
        // Each word in any field: "egypt" in the location, "cto" in the headline.
        assert_eq!(ids(&search("egypt cto")), ["ahmed-ali"]);
        // In the profile URL too.
        assert_eq!(ids(&search("omar")), ["omar"]);
        assert!(search("recruiter dubai").leads.is_empty());
        assert_eq!(search("  ").total, 3);
    }

    #[test]
    fn keeps_the_leads_a_regular_expression_matches_in_any_field() {
        let matching = |pattern: &str| {
            let query = query(|query| query.regex = Some(pattern.to_string()));
            select_lead_page(list(), &[], &query)
        };

        assert_eq!(ids(&matching("(?i)^ahmed").unwrap()), ["ahmed-ali"]);
        assert_eq!(ids(&matching("Fawry|UAE").unwrap()), ["jane-doe", "omar"]);
        // Case-sensitive unless asked otherwise.
        assert!(matching("^ahmed").unwrap().leads.is_empty());
        let refused = matching("(unclosed").unwrap_err();
        assert!(
            refused.starts_with("not a valid regular expression"),
            "{refused}"
        );
    }

    #[test]
    fn keeps_the_leads_any_member_given_owns_and_counts_theirs_alone() {
        // Every lead of list() is Omar's but Ahmed, given to Sara.
        let mut leads = list();
        if let Some(ahmed) = leads.iter_mut().find(|lead| lead.id == "ahmed-ali") {
            ahmed.owner_id = "sara".to_string();
        }
        let owned_by = |owners: &[&str]| query(|query| query.owners = texts(owners));

        let page = select_lead_page(leads.clone(), &run_order(), &owned_by(&["sara"])).unwrap();
        assert_eq!(ids(&page), vec!["ahmed-ali"]);
        // Ahmed is dormant: Sara's counts hold him alone.
        let counted = count_leads_by_tab(&leads, &run_order(), &owned_by(&["sara"])).unwrap();
        assert_eq!(
            (counted.all, counted.dormant, counted.active.all),
            (1, 1, 0)
        );
        // Either member's: everyone; a member owning none: no one.
        let both = select_lead_page(leads.clone(), &[], &owned_by(&["sara", "omar"])).unwrap();
        assert_eq!(both.total, 3);
        assert_eq!(
            select_lead_page(leads, &[], &owned_by(&["jane"]))
                .unwrap()
                .total,
            0
        );
    }

    #[test]
    fn keeps_the_leads_in_any_stage_given_never_one_undecided() {
        // Jane is warm, Omar invited; Ahmed's stage was never decided.
        let mut leads = list();
        for lead in &mut leads {
            lead.stage = match lead.id.as_str() {
                "jane-doe" => Some(Stage::Warm),
                "omar" => Some(Stage::Invited),
                _ => None,
            };
        }
        let in_stages = |stages: &[Stage]| query(|query| query.stages = stages.to_vec());

        let warm_page = select_lead_page(leads.clone(), &[], &in_stages(&[Stage::Warm])).unwrap();
        let either_page = select_lead_page(
            leads.clone(),
            &[],
            &in_stages(&[Stage::Warm, Stage::Invited]),
        )
        .unwrap();
        let every_page = select_lead_page(leads, &[], &in_stages(&[])).unwrap();

        assert_eq!(ids(&warm_page), vec!["jane-doe"]);
        assert_eq!(either_page.total, 2, "Ahmed undecided is in neither");
        assert_eq!(every_page.total, 3, "no stage asked: everyone");
    }

    #[test]
    fn keeps_the_leads_of_any_tag_given_and_counts_theirs_alone() {
        // Jane is a Champion at a Hiring and Customer company; Omar is a Champion at a Customer;
        // Ahmed is a Buyer at no tagged company.
        let mut leads = list();
        for lead in &mut leads {
            let (tags, company_tags): (&[&str], &[&str]) = match lead.id.as_str() {
                "jane-doe" => (&["champion"], &["hiring", "customer"]),
                "omar" => (&["champion"], &["customer"]),
                _ => (&["buyer"], &[]),
            };
            lead.tag_ids = texts(tags);
            lead.company_tag_ids = texts(company_tags);
        }
        let tagged = |lead_tags: &[&str], company_tags: &[&str]| {
            query(|query| {
                query.lead_tags = texts(lead_tags);
                query.company_tags = texts(company_tags);
            })
        };
        let listed = |query: &Query| {
            let page = select_lead_page(leads.clone(), &run_order(), query).unwrap();
            ids(&page)
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(listed(&tagged(&["champion"], &[])), ["jane-doe", "omar"]);
        assert_eq!(listed(&tagged(&[], &["hiring"])), ["jane-doe"]);
        // Any of the tags given: a Champion or a Buyer is every lead.
        assert_eq!(
            listed(&tagged(&["champion", "buyer"], &[])),
            ["jane-doe", "ahmed-ali", "omar"]
        );
        // Both filters must hold: a Buyer at a Hiring company is no one.
        assert!(listed(&tagged(&["buyer"], &["hiring"])).is_empty());
        assert!(listed(&tagged(&["ceo"], &[])).is_empty());
        // Customer's leads are Jane (active, other) and Omar (active, high).
        let counted =
            count_leads_by_tab(&leads, &run_order(), &tagged(&[], &["customer"])).unwrap();
        assert_eq!(
            (counted.all, counted.active.high, counted.dormant),
            (2, 1, 0)
        );
    }

    #[test]
    fn combines_the_filters() {
        let both = query(|query| {
            query.search = Some("egypt".to_string());
            query.regex = Some("(?i)recruiter".to_string());
        });

        assert_eq!(
            ids(&select_lead_page(list(), &[], &both).unwrap()),
            ["jane-doe"]
        );
    }

    #[test]
    fn pages_through_the_matching_leads() {
        let many: Vec<Lead> = (0..120)
            .map(|n| lead(&format!("lead-{n}"), "Someone", "Recruiter", "Cairo"))
            .collect();
        let page = |cursor: Option<&str>, limit: Option<u32>| {
            let query = query(|query| {
                query.cursor = cursor.map(str::to_string);
                query.limit = limit;
            });
            select_lead_page(many.clone(), &[], &query).unwrap()
        };

        let first = page(None, None);
        assert_eq!(
            (first.leads.len(), first.total, first.next.as_deref()),
            (50, 120, Some("lead-50"))
        );
        let last = page(Some("lead-100"), None);
        assert_eq!((last.leads.len(), last.next), (20, None));
        assert_eq!(
            last.leads.first().map(|lead| lead.id.as_str()),
            Some("lead-100")
        );
        // The leads before the cursor removed meanwhile: the page still starts at it.
        let fewer: Vec<Lead> = many.iter().skip(30).cloned().collect();
        let query_from_50 = query(|query| query.cursor = Some("lead-50".to_string()));
        let next = select_lead_page(fewer, &[], &query_from_50).unwrap();
        assert_eq!(
            next.leads.first().map(|lead| lead.id.as_str()),
            Some("lead-50")
        );
        // A cursor no longer matching: nothing.
        let gone = page(Some("lead-500"), None);
        assert_eq!((gone.leads.len(), gone.total, gone.next), (0, 120, None));
        // A limit outside 1 to 100 is taken as the nearest.
        assert_eq!(page(None, Some(500)).leads.len(), 100);
        assert_eq!(page(None, Some(0)).leads.len(), 1);
    }
}
