//! The publications that did best, all their channels together: the most interactions, and the
//! highest rate, for the window to list and the agent to learn from.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::insights::measured::{Measured, rate_of};

/// How many each list holds.
pub const TOP: usize = 5;

/// The longest title a ranked publication shows, in characters.
const TITLE_CHARS: usize = 100;

/// The two lists. In JSON:
///
/// ```json
/// { "byInteractions": [{ "id": "g7", "title": "Hiring is a team sport.", "at": 1792000000000,
///                        "interactions": 78, "impressions": 1200, "rate": 0.038 }, …],
///   "byRate": [ … ] }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Top {
    pub by_interactions: Vec<Ranked>,
    /// Only publications with impressions counted (LinkedIn), as a rate needs them.
    pub by_rate: Vec<Ranked>,
}

/// A publication, all its channels' figures together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ranked {
    /// Publora's post group id.
    pub id: String,
    /// Its first line, cut at 100 characters.
    pub title: String,
    /// When it went out, in milliseconds: its earliest channel's.
    pub at: i64,
    /// What people did on it, on every channel.
    pub interactions: u64,
    /// How many times it was shown where counted; none where none is.
    pub impressions: Option<u64>,
    /// The interactions on the channels counting impressions, over those impressions.
    pub rate: Option<f64>,
}

/// What a publication adds up to as its posts are read.
struct Tally<'a> {
    title: &'a str,
    at: i64,
    interactions: u64,
    impressions: Option<u64>,
    rated: u64,
}

/// The best of `measured`'s publications, by interactions and by rate, 5 each, a tie going to
/// the latest out.
///
///   g1: LinkedIn 1,200 impressions, 46 interactions + Bluesky 32 → 78 interactions, rate 0.038
///   g2: LinkedIn 400 impressions, 30 interactions → 30, rate 0.075
///   by interactions: g1, g2; by rate: g2, g1
pub fn top(measured: &[Measured]) -> Top {
    let ranked = ranked(measured);
    let mut by_interactions = ranked.clone();
    by_interactions.sort_by(|a, b| b.interactions.cmp(&a.interactions).then(b.at.cmp(&a.at)));
    by_interactions.truncate(TOP);
    let mut by_rate: Vec<Ranked> = ranked
        .into_iter()
        .filter(|each| each.rate.is_some())
        .collect();
    by_rate.sort_by(|a, b| {
        let (a_rate, b_rate) = (a.rate.unwrap_or_default(), b.rate.unwrap_or_default());
        b_rate.total_cmp(&a_rate).then(b.at.cmp(&a.at))
    });
    by_rate.truncate(TOP);
    Top {
        by_interactions,
        by_rate,
    }
}

/// Each publication of `measured`, its channels' figures added up.
fn ranked(measured: &[Measured]) -> Vec<Ranked> {
    let mut tallies: BTreeMap<&str, Tally<'_>> = BTreeMap::new();
    for post in measured {
        let interactions = post.interactions();
        let tally = tallies
            .entry(post.publication_id.as_str())
            .or_insert(Tally {
                title: &post.content,
                at: post.at,
                interactions: 0,
                impressions: None,
                rated: 0,
            });
        tally.at = tally.at.min(post.at);
        tally.interactions += interactions;
        if let Some(impressions) = post.metrics.impressions {
            tally.impressions = Some(tally.impressions.unwrap_or_default() + impressions);
            tally.rated += interactions;
        }
    }
    tallies
        .into_iter()
        .map(|(id, tally)| Ranked {
            id: id.to_string(),
            title: title_of(tally.title),
            at: tally.at,
            interactions: tally.interactions,
            impressions: tally.impressions,
            rate: tally
                .impressions
                .and_then(|impressions| rate_of(tally.rated, impressions)),
        })
        .collect()
}

/// A publication's first line that has words, cut at 100 characters with "…".
///
/// "\nHiring is a team sport.\nAnd…" → "Hiring is a team sport."
fn title_of(content: &str) -> String {
    let line = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insights::measured::tests::post;

    // The example above: g1 has more interactions, g2 the higher rate.
    #[test]
    fn ranks_by_interactions_and_by_rate() {
        let read = top(&[
            post("g1", "linkedin-j", 2, Some(1_200), 46),
            post("g1", "bluesky-j", 1, None, 32),
            post("g2", "linkedin-j", 3, Some(400), 30),
            post("g3", "bluesky-j", 4, None, 5),
        ]);
        let ids = |list: &[Ranked]| list.iter().map(|each| each.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&read.by_interactions), ["g1", "g2", "g3"]);
        assert_eq!(ids(&read.by_rate), ["g2", "g1"]);
        let first = &read.by_interactions[0];
        assert_eq!(
            (first.interactions, first.impressions, first.at),
            (78, Some(1_200), 1)
        );
        assert!((first.rate.unwrap() - 46.0 / 1_200.0).abs() < 1e-12);
    }

    #[test]
    fn titles_a_publication_by_its_first_line() {
        assert_eq!(
            title_of("\nHiring is a team sport.\nAnd more."),
            "Hiring is a team sport."
        );
        let long = title_of(&"word ".repeat(40));
        assert_eq!(long.chars().count(), 100);
        assert!(long.ends_with('…'));
    }
}
