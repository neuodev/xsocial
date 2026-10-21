//! Searching the list of leads, a page at a time: what `list_leads` answers, for Claude and for
//! the Chrome extension's panel. A list of 1,500 leads sent whole is over a megabyte, more than
//! Chrome takes in one message (src/chrome.rs), so the answer is a page of at most [`MAX_LIMIT`].
//!
//! Every filter is optional, and those given must all hold:
//!
//! | filter     | keeps a lead whose…                                                       |
//! | ---------- | ------------------------------------------------------------------------- |
//! | `profiles` | profile is one of these, in any form ("eg.linkedin.com/in/Jane-Doe/")     |
//! | `search`   | name, headline, location or profile holds every word, whatever the case   |
//! | `regex`    | name, headline, location or profile matches the regular expression        |
//!
//! For example, `search: "recruiter cairo"` keeps "Senior Recruiter" in "Cairo, Egypt", and
//! `regex: "(?i)^ahmed"` keeps the leads whose name (or another field) starts with Ahmed.
//!
//! Pure: the leads and the query come in as values, so each filter is a test.

use std::collections::HashSet;

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::leads::{Lead, canonical_url};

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
    /// How many matching leads to skip: the `next` of the page before. 0 when left out.
    pub offset: Option<u32>,
    /// How many leads a page holds, 1 to 100; 50 when left out.
    pub limit: Option<u32>,
}

/// One page of the leads matching a query, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub leads: Vec<Lead>,
    /// How many leads match, across every page.
    pub total: u32,
    /// The `offset` of the next page; `None` after the last.
    pub next: Option<u32>,
}

/// The page of `leads` (the list, oldest first) that `query` asks for; or why the query cannot
/// be run, as for a regular expression that does not parse. A limit outside 1 to 100 is taken
/// as the nearest of them.
///
/// For 120 matching leads, a limit of 50: offset 0 → leads 1–50, next 50; offset 50 → 51–100,
/// next 100; offset 100 → 101–120, no next; offset 200 → none, no next.
pub fn select(leads: Vec<Lead>, query: &Query) -> Result<Page, String> {
    let matcher = Matcher::new(query)?;
    let matching: Vec<Lead> = leads
        .into_iter()
        .filter(|lead| matcher.keeps(lead))
        .collect();
    let total = count(matching.len());
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let end = offset.saturating_add(limit);
    Ok(Page {
        leads: matching
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect(),
        total,
        next: (end < total).then_some(end),
    })
}

/// A query's filters, made ready once rather than for each lead: the profiles canonical, the
/// words lowercased, the regular expression compiled.
struct Matcher {
    profiles: Option<HashSet<String>>,
    words: Vec<String>,
    regex: Option<Regex>,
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
        })
    }

    // Whether the lead passes every filter given.
    fn keeps(&self, lead: &Lead) -> bool {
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
            linkedin_url: format!("https://www.linkedin.com/in/{slug}"),
            name: Some(name.to_string()),
            picture_url: None,
            headline: Some(headline.to_string()),
            location: Some(location.to_string()),
            created_at: 1,
            removed_at: None,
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

    #[test]
    fn lists_every_lead_without_a_filter() {
        let page = select(list(), &Query::default()).unwrap();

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

        assert_eq!(ids(&select(list(), &only).unwrap()), ["jane-doe", "omar"]);
    }

    #[test]
    fn keeps_the_leads_holding_every_word_whatever_the_case() {
        let search = |words: &str| {
            let query = query(|query| query.search = Some(words.to_string()));
            select(list(), &query).unwrap()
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
            select(list(), &query)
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
    fn combines_the_filters() {
        let both = query(|query| {
            query.search = Some("egypt".to_string());
            query.regex = Some("(?i)recruiter".to_string());
        });

        assert_eq!(ids(&select(list(), &both).unwrap()), ["jane-doe"]);
    }

    #[test]
    fn pages_through_the_matching_leads() {
        let many: Vec<Lead> = (0..120)
            .map(|n| lead(&format!("lead-{n}"), "Someone", "Recruiter", "Cairo"))
            .collect();
        let page = |offset: Option<u32>, limit: Option<u32>| {
            let query = query(|query| {
                query.offset = offset;
                query.limit = limit;
            });
            select(many.clone(), &query).unwrap()
        };

        let first = page(None, None);
        assert_eq!(
            (first.leads.len(), first.total, first.next),
            (50, 120, Some(50))
        );
        let last = page(Some(100), None);
        assert_eq!((last.leads.len(), last.next), (20, None));
        assert_eq!(
            last.leads.first().map(|lead| lead.id.as_str()),
            Some("lead-100")
        );
        let past = page(Some(200), None);
        assert_eq!((past.leads.len(), past.total, past.next), (0, 120, None));
        // A limit outside 1 to 100 is taken as the nearest.
        assert_eq!(page(None, Some(500)).leads.len(), 100);
        assert_eq!(page(None, Some(0)).leads.len(), 1);
    }
}
