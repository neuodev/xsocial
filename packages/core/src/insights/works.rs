//! What works: the median interaction rate of the posts of each kind, compared four ways: by
//! what they carried, their content tags, their length, and whether they were drafted from a ref.
//! Only posts with a rate count (impressions counted: LinkedIn's).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::insights::measured::{Measured, median};

/// Under this many characters, a post is short: a couple of lines.
pub const SHORT_CHARS: usize = 300;

/// From this many characters, a post is long: past LinkedIn's "…see more" several times over.
pub const LONG_CHARS: usize = 1_300;

/// The four comparisons, each group the best first. In JSON:
///
/// ```json
/// { "formats": [{ "key": "document", "posts": 4, "rate": 0.052 }, …],
///   "tags": [{ "key": "Hiring", "posts": 6, "rate": 0.044 }, …],
///   "lengths": [{ "key": "medium", … }], "sources": [{ "key": "ref", … }] }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WhatWorks {
    /// By what posts carried: `text`, `image`, `video`, `document`.
    pub formats: Vec<Group>,
    /// By content tag, by its name; a post with two tags counts in both.
    pub tags: Vec<Group>,
    /// By length: `short` (under 300 characters), `medium`, `long` (1,300 or more).
    pub lengths: Vec<Group>,
    /// By where it came from: `ref` (drafted from a ref) or `own`.
    pub sources: Vec<Group>,
}

/// One group of posts: what they share, how many there were, and their median rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Group {
    pub key: String,
    pub posts: u32,
    pub rate: f64,
}

/// The four comparisons of `measured`.
///
///   a document at 5.2%, a document at 4.8%, an image at 2.0%, text at 3.0% →
///   formats: document 5.0% (2 posts), text 3.0% (1), image 2.0% (1)
pub fn what_works(measured: &[Measured]) -> WhatWorks {
    WhatWorks {
        formats: grouped(measured, |post| vec![post.format.as_str().to_string()]),
        tags: grouped(measured, |post| post.tags.clone()),
        lengths: grouped(measured, |post| vec![length_of(&post.content).to_string()]),
        sources: grouped(measured, |post| vec![source_of(post).to_string()]),
    }
}

/// The posts with a rate, grouped by the keys `keys` gives each, each group's median rate, the
/// highest first, a tie by key.
fn grouped(measured: &[Measured], keys: impl Fn(&Measured) -> Vec<String>) -> Vec<Group> {
    let mut rates: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for post in measured {
        let Some(rate) = post.rate() else {
            continue;
        };
        for key in keys(post) {
            rates.entry(key).or_default().push(rate);
        }
    }
    let mut groups: Vec<Group> = rates
        .into_iter()
        .filter_map(|(key, rates)| {
            let posts = u32::try_from(rates.len()).unwrap_or(u32::MAX);
            Some(Group {
                key,
                posts,
                rate: median(rates)?,
            })
        })
        .collect();
    groups.sort_by(|a, b| b.rate.total_cmp(&a.rate).then_with(|| a.key.cmp(&b.key)));
    groups
}

/// A text's length, in characters (not bytes: "تحوّل" is 5).
///
/// | characters | length   |
/// | ---------- | -------- |
/// | 120        | `short`  |
/// | 300        | `medium` |
/// | 1,299      | `medium` |
/// | 1,300      | `long`   |
pub fn length_of(content: &str) -> &'static str {
    let chars = content.chars().count();
    if chars < SHORT_CHARS {
        return "short";
    }
    if chars < LONG_CHARS {
        return "medium";
    }
    "long"
}

/// Where a post came from: `ref` for one drafted from a ref, else `own`.
fn source_of(post: &Measured) -> &'static str {
    if post.from_ref { "ref" } else { "own" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insights::measured::Format;
    use crate::insights::measured::tests::post;

    /// A LinkedIn post of `format`, with a rate of `per_mille` ‰ (1,000 impressions).
    fn of(id: &str, format: Format, per_mille: u64) -> Measured {
        let mut made = post(id, "linkedin-j", 0, Some(1_000), per_mille);
        made.format = format;
        made
    }

    // The example above: documents first, at the median of 5.2% and 4.8%.
    #[test]
    fn compares_the_formats_by_median_rate() {
        let read = what_works(&[
            of("a", Format::Document, 52),
            of("b", Format::Document, 48),
            of("c", Format::Image, 20),
            of("d", Format::Text, 30),
            post("e", "bluesky-j", 0, None, 99),
        ]);
        let formats: Vec<(&str, u32)> = read
            .formats
            .iter()
            .map(|group| (group.key.as_str(), group.posts))
            .collect();
        assert_eq!(formats, [("document", 2), ("text", 1), ("image", 1)]);
        assert!((read.formats[0].rate - 0.05).abs() < 1e-12);
    }

    // A post counts under each of its tags; the length and source groups too.
    #[test]
    fn groups_by_tag_length_and_source() {
        let mut tagged = of("a", Format::Text, 40);
        tagged.tags = vec!["Hiring".to_string(), "Culture".to_string()];
        tagged.from_ref = true;
        let read = what_works(&[tagged, of("b", Format::Text, 10)]);
        let tags: Vec<&str> = read.tags.iter().map(|group| group.key.as_str()).collect();
        assert_eq!(tags, ["Culture", "Hiring"]);
        let sources: Vec<&str> = read
            .sources
            .iter()
            .map(|group| group.key.as_str())
            .collect();
        assert_eq!(sources, ["ref", "own"]);
        assert_eq!(read.lengths[0].key, "short");
        assert_eq!(length_of(&"x".repeat(300)), "medium");
        assert_eq!(length_of(&"x".repeat(1_300)), "long");
        assert_eq!(length_of("تحوّل"), "short");
    }
}
