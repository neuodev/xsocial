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
//! | `tier`        | tier is this one: fresh, active, quiet or dormant (src/priority.rs)     |
//! | `importance`  | band within its tier is this one: high, medium or other                 |
//! | `owner`       | owner (the member it is assigned to) is this user                       |
//! | `tags`        | lead tags hold any, all or none of these, as the filter's `mode` says   |
//! | `companyTags` | companies' tags hold any, all or none of these, the same way            |
//!
//! For example, `search: "recruiter cairo"` keeps "Senior Recruiter" in "Cairo, Egypt",
//! `regex: "(?i)^ahmed"` keeps the leads whose name (or another field) starts with Ahmed, and
//! `tier: "active", importance: "high"` keeps the active leads with a post of high importance.
//!
//! The leads come oldest first, or with `order: "run"` in the order a run checks them. [`counts`]
//! tells how many match in each tier and band, the Leads screen's tabs, and how many hold each
//! tag, its tag filters' choices.
//!
//! Pure: the leads, their places in the run's order and the query come in as values, so each
//! filter is a test.

use std::collections::{HashMap, HashSet};

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::leads::{Lead, canonical_url};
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
    /// Only the leads of this tier, by their latest post: "fresh" (never checked), "active"
    /// (posted in the last 14 days), "quiet" (15 to 60) or "dormant" (longer ago, or never).
    pub tier: Option<Tier>,
    /// Only the leads of this importance within their tier, by their posts of the last 60 days
    /// as Claude judged them: "high" (one of high importance), "medium" (one of medium, none of
    /// high) or "other". Fresh and dormant leads are all "other".
    pub importance: Option<Band>,
    /// Only the leads this member owns (is assigned), by their user id, as `list_org_members`
    /// names them.
    pub owner: Option<String>,
    /// Only the leads whose lead tags (list_subject_tags with "lead") pass this filter.
    pub tags: Option<TagFilter>,
    /// Only the leads whose companies' tags (list_subject_tags with "company") pass this filter:
    /// a lead holds the tags of every company it works at.
    pub company_tags: Option<TagFilter>,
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

/// A filter on a set of tags, by id: a lead passes when its tags hold any of `ids`, all of them,
/// or none, as `mode` says. With no ids, every lead passes.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagFilter {
    /// The tags' ids, from list_subject_tags.
    pub ids: Vec<String>,
    /// "any" (holds one at least), "all" (holds every one) or "exclude" (holds none).
    pub mode: TagMode,
}

/// How a [`TagFilter`]'s tags must be held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagMode {
    Any,
    All,
    Exclude,
}

text_enum!(TagMode {
    Any => "any",
    All => "all",
    Exclude => "exclude",
});

impl TagFilter {
    // Whether tags `held` pass: [a] passes any of [a, b], but neither all of them nor excluding
    // them. With no ids every lead passes: all and exclude hold of nothing, and any is made to.
    fn keeps(&self, held: &[String]) -> bool {
        let holds = |id: &String| held.contains(id);
        match self.mode {
            TagMode::Any => self.ids.is_empty() || self.ids.iter().any(holds),
            TagMode::All => self.ids.iter().all(holds),
            TagMode::Exclude => !self.ids.iter().any(holds),
        }
    }
}

/// How many leads match a query's other filters (all but `tier` and `importance`) in each tier,
/// and in each band of the active and quiet tiers, whose leads have posts to judge: the Leads
/// screen's tabs, each with its count. Then how many hold each tag, under every filter but
/// their own set's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    /// Every tier together.
    pub all: u32,
    pub fresh: u32,
    pub active: Bands,
    pub quiet: Bands,
    pub dormant: u32,
    /// How many leads hold each lead tag, by its id, under every filter but `tags`; a tag no
    /// lead holds is left out.
    pub leads_by_tag: HashMap<String, u32>,
    /// How many leads hold each company tag, by its id, under every filter but `companyTags`.
    pub leads_by_company_tag: HashMap<String, u32>,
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
/// a run checks them, with their tiers and bands (`priority::ranked`). A limit outside 1 to 100
/// is taken as the nearest of them.
///
/// Paged by a lead rather than an offset: a page starts at the lead `cursor` names, wherever it
/// stands in the order now, so removing leads before it does not shift the next page. A cursor
/// no longer among the matching leads (removed since) gives an empty page.
///
/// For leads a to e matching, a limit of 2: no cursor → a b, next c; cursor c → c d, next e;
/// cursor e → e, no next; cursor z → none, no next.
pub fn select(leads: Vec<Lead>, ranked: &[Ranked], query: &Query) -> Result<Page, String> {
    let matcher = Matcher::new(query)?;
    let places = places(ranked);
    let mut matching: Vec<Lead> = leads
        .into_iter()
        .filter(|lead| matcher.keeps(lead, places.get(lead.id.as_str())))
        .collect();
    if query.order == Some(Order::Run) {
        // A lead the order does not know of, added since it was read, comes last.
        matching.sort_by_key(|lead| {
            places
                .get(lead.id.as_str())
                .map_or(usize::MAX, |(place, _)| *place)
        });
    }
    let total = count(matching.len());
    let start = match &query.cursor {
        None => 0,
        Some(cursor) => matching
            .iter()
            .position(|lead| &lead.id == cursor)
            .unwrap_or(matching.len()),
    };
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let end = start.saturating_add(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = matching.get(end).map(|lead| lead.id.clone());
    Ok(Page {
        leads: matching.into_iter().skip(start).take(end - start).collect(),
        total,
        next,
    })
}

/// How many leads match `query` in each tier and band, its own `tier` and `importance` left
/// aside (every tab counts under the same search), and how many hold each tag, its own set's
/// filter left aside; or why the query cannot be run.
///
/// For leads Jane (active, high), Omar (active, other), Sara (dormant) and a lead the order does
/// not know of yet: `{ all: 4, fresh: 0, active: { all: 2, high: 1, medium: 0, other: 1 },
/// quiet: { all: 0, … }, dormant: 1 }`. The lead not known counts in `all` only.
pub fn counts(leads: &[Lead], ranked: &[Ranked], query: &Query) -> Result<Counts, String> {
    let across = Query {
        tier: None,
        importance: None,
        ..query.clone()
    };
    let matcher = Matcher::new(&across)?;
    let places = places(ranked);
    let matching: Vec<&Lead> = leads
        .iter()
        .filter(|lead| matcher.keeps(lead, None))
        .collect();
    let standings: Vec<&Ranked> = matching
        .iter()
        .filter_map(|lead| places.get(lead.id.as_str()))
        .map(|(_, standing)| *standing)
        .collect();
    let of = |tier: Tier, band: Option<Band>| {
        let within = standings
            .iter()
            .filter(|standing| standing.tier == tier)
            .filter(|standing| band.is_none_or(|band| standing.band == band))
            .count();
        count(within)
    };
    let bands = |tier: Tier| Bands {
        all: of(tier, None),
        high: of(tier, Some(Band::High)),
        medium: of(tier, Some(Band::Medium)),
        other: of(tier, Some(Band::Other)),
    };
    // The leads matching `narrowed`: the query with one set's tag filter dropped.
    let matching_under = |narrowed: Query| -> Result<Vec<&Lead>, String> {
        let matcher = Matcher::new(&narrowed)?;
        Ok(leads
            .iter()
            .filter(|lead| matcher.keeps(lead, places.get(lead.id.as_str())))
            .collect())
    };
    let matching_but_tags = matching_under(Query {
        tags: None,
        ..query.clone()
    })?;
    let matching_but_company_tags = matching_under(Query {
        company_tags: None,
        ..query.clone()
    })?;
    Ok(Counts {
        all: count(matching.len()),
        fresh: of(Tier::Fresh, None),
        active: bands(Tier::Active),
        quiet: bands(Tier::Quiet),
        dormant: of(Tier::Dormant, None),
        leads_by_tag: tally(&matching_but_tags, |lead| &lead.tag_ids),
        leads_by_company_tag: tally(&matching_but_company_tags, |lead| &lead.company_tag_ids),
    })
}

/// How many of `leads` hold each tag `held` reads, by its id: Jane [a, b] and Omar [a] give
/// { a: 2, b: 1 }.
fn tally<'a>(leads: &[&'a Lead], held: impl Fn(&'a Lead) -> &'a [String]) -> HashMap<String, u32> {
    let mut leads_by_tag = HashMap::new();
    for id in leads.iter().flat_map(|lead| held(lead)) {
        *leads_by_tag.entry(id.clone()).or_insert(0) += 1;
    }
    leads_by_tag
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
    tier: Option<Tier>,
    band: Option<Band>,
    owner: Option<String>,
    tags: Option<TagFilter>,
    company_tags: Option<TagFilter>,
}

impl Matcher {
    fn new(query: &Query) -> Result<Self, String> {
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
            tier: query.tier,
            band: query.importance,
            owner: query.owner.clone(),
            tags: query.tags.clone(),
            company_tags: query.company_tags.clone(),
        })
    }

    // Whether the lead passes every filter given; `place` is its place and standing in the run's
    // order, `None` for a lead the order does not know of, which no tier or band filter keeps.
    fn keeps(&self, lead: &Lead, place: Option<&(usize, &Ranked)>) -> bool {
        let standing = place.map(|(_, standing)| *standing);
        let tier = self
            .tier
            .is_none_or(|tier| standing.is_some_and(|standing| standing.tier == tier));
        let band = self
            .band
            .is_none_or(|band| standing.is_some_and(|standing| standing.band == band));
        // Its owner, when one is asked for: "u1" keeps the leads assigned to that member alone.
        let owner = self
            .owner
            .as_ref()
            .is_none_or(|owner| &lead.owner_id == owner);
        let tags = self
            .tags
            .as_ref()
            .is_none_or(|filter| filter.keeps(&lead.tag_ids));
        let company_tags = self
            .company_tags
            .as_ref()
            .is_none_or(|filter| filter.keeps(&lead.company_tag_ids));
        if !(tier && band && owner && tags && company_tags) {
            return false;
        }
        let fields = fields(lead);
        let profile = self
            .profiles
            .as_ref()
            .is_none_or(|profiles| profiles.contains(&lead.linkedin_url));
        let words = self.words.iter().all(|word| {
            fields
                .iter()
                .any(|field| field.to_lowercase().contains(word.as_str()))
        });
        let regex = self
            .regex
            .as_ref()
            .is_none_or(|regex| fields.iter().any(|field| regex.is_match(field)));
        profile && words && regex
    }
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
    fn keeps_the_leads_of_a_tier_and_band() {
        let only = |tier: Option<Tier>, importance: Option<Band>| {
            let query = query(|query| {
                query.tier = tier;
                query.importance = importance;
            });
            ids(&select(list(), &run_order(), &query).unwrap())
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(only(Some(Tier::Active), None), ["jane-doe", "omar"]);
        assert_eq!(only(Some(Tier::Active), Some(Band::High)), ["omar"]);
        assert_eq!(only(None, Some(Band::Other)), ["jane-doe", "ahmed-ali"]);
        assert!(only(Some(Tier::Fresh), None).is_empty());
    }

    #[test]
    fn a_lead_the_order_does_not_know_of_passes_no_tier() {
        let order = vec![standing("omar", Tier::Active, Band::High)];
        let active = query(|query| query.tier = Some(Tier::Active));

        assert_eq!(ids(&select(list(), &order, &active).unwrap()), ["omar"]);
    }

    #[test]
    fn lists_the_leads_in_run_order_when_asked() {
        let run = query(|query| query.order = Some(Order::Run));
        // Only Jane is known to the order: the others, added since, come after her, oldest
        // first among themselves.
        let only_jane = [standing("jane-doe", Tier::Active, Band::Other)];

        assert_eq!(
            ids(&select(list(), &run_order(), &run).unwrap()),
            ["omar", "jane-doe", "ahmed-ali"]
        );
        assert_eq!(
            ids(&select(list(), &only_jane, &run).unwrap()),
            ["jane-doe", "ahmed-ali", "omar"]
        );
        // Oldest first otherwise.
        assert_eq!(
            ids(&select(list(), &run_order(), &Query::default()).unwrap()),
            ["jane-doe", "ahmed-ali", "omar"]
        );
    }

    #[test]
    fn counts_each_tab_under_the_search_whatever_its_tier_filter() {
        // In Egypt: Jane (active, other) and Ahmed (dormant); the tier asked for is left aside.
        let egypt = query(|query| {
            query.search = Some("egypt".to_string());
            query.tier = Some(Tier::Fresh);
        });

        let counted = counts(&list(), &run_order(), &egypt).unwrap();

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
                ..Counts::default()
            }
        );
    }

    #[test]
    fn counts_a_lead_the_order_does_not_know_of_in_all_only() {
        let order = vec![standing("omar", Tier::Active, Band::High)];

        let counted = counts(&list(), &order, &Query::default()).unwrap();

        assert_eq!((counted.all, counted.active.all), (3, 1));
    }

    #[test]
    fn lists_every_lead_without_a_filter() {
        let page = select(list(), &[], &Query::default()).unwrap();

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
            ids(&select(list(), &[], &only).unwrap()),
            ["jane-doe", "omar"]
        );
    }

    #[test]
    fn keeps_the_leads_holding_every_word_whatever_the_case() {
        let search = |words: &str| {
            let query = query(|query| query.search = Some(words.to_string()));
            select(list(), &[], &query).unwrap()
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
            select(list(), &[], &query)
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
    fn keeps_the_leads_a_member_owns_and_counts_theirs_alone() {
        // Every lead of list() is Omar's but Ahmed, given to Sara.
        let mut leads = list();
        if let Some(ahmed) = leads.iter_mut().find(|lead| lead.id == "ahmed-ali") {
            ahmed.owner_id = "sara".to_string();
        }
        let sara = query(|query| query.owner = Some("sara".to_string()));

        let page = select(leads.clone(), &run_order(), &sara).unwrap();
        assert_eq!(ids(&page), vec!["ahmed-ali"]);
        // Ahmed is dormant: Sara's counts hold him alone.
        let counted = counts(&leads, &run_order(), &sara).unwrap();
        assert_eq!(
            (counted.all, counted.dormant, counted.active.all),
            (1, 1, 0)
        );
    }

    // list() tagged: Jane a decision maker ("dm") and champion ("ch") at a hiring company ("hi"),
    // Ahmed a decision maker, Omar at a hiring company.
    fn tagged() -> Vec<Lead> {
        list()
            .into_iter()
            .map(|lead| {
                let (tags, company_tags): (&[&str], &[&str]) = match lead.id.as_str() {
                    "jane-doe" => (&["dm", "ch"], &["hi"]),
                    "ahmed-ali" => (&["dm"], &[]),
                    _ => (&[], &["hi"]),
                };
                Lead {
                    tag_ids: owned(tags),
                    company_tag_ids: owned(company_tags),
                    ..lead
                }
            })
            .collect()
    }

    fn filter(mode: TagMode, ids: &[&str]) -> Option<TagFilter> {
        Some(TagFilter {
            ids: owned(ids),
            mode,
        })
    }

    fn owned(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn keeps_the_leads_holding_any_all_or_none_of_the_tags() {
        let only = |build: fn(&mut Query)| {
            ids(&select(tagged(), &[], &query(build)).unwrap())
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            only(|query| query.tags = filter(TagMode::Any, &["dm", "ch"])),
            ["jane-doe", "ahmed-ali"]
        );
        assert_eq!(
            only(|query| query.tags = filter(TagMode::All, &["dm", "ch"])),
            ["jane-doe"]
        );
        assert_eq!(
            only(|query| query.tags = filter(TagMode::Exclude, &["dm"])),
            ["omar"]
        );
        assert_eq!(
            only(|query| query.company_tags = filter(TagMode::Any, &["hi"])),
            ["jane-doe", "omar"]
        );
        // No ids: no filter.
        assert_eq!(
            only(|query| query.tags = filter(TagMode::Any, &[])).len(),
            3
        );
    }

    #[test]
    fn counts_each_tag_under_every_other_filter() {
        let narrowed = query(|query| {
            query.tier = Some(Tier::Active);
            query.tags = filter(TagMode::Any, &["ch"]);
            query.company_tags = filter(TagMode::Any, &["hi"]);
        });

        let counted = counts(&tagged(), &run_order(), &narrowed).unwrap();

        // Lead tags under the tier and company filters: Jane and Omar, active at hiring companies.
        assert_eq!(
            counted.leads_by_tag,
            HashMap::from([("dm".to_string(), 1), ("ch".to_string(), 1)])
        );
        // Company tags under the tier and lead-tag filters: Jane, the active champion.
        assert_eq!(
            counted.leads_by_company_tag,
            HashMap::from([("hi".to_string(), 1)])
        );
        // The tiers under both tag filters: Jane alone.
        assert_eq!((counted.all, counted.active.all), (1, 1));
    }

    #[test]
    fn combines_the_filters() {
        let both = query(|query| {
            query.search = Some("egypt".to_string());
            query.regex = Some("(?i)recruiter".to_string());
        });

        assert_eq!(ids(&select(list(), &[], &both).unwrap()), ["jane-doe"]);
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
            select(many.clone(), &[], &query).unwrap()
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
        let next = select(fewer, &[], &query_from_50).unwrap();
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
