//! What Insights reads: a post of a publication on one channel that went out, with its figures
//! (Publora's, `metrics`), and what is read from them: its interactions and their rate.

use chrono::{DateTime, TimeZone};

use crate::metrics::Metrics;
use crate::publications::MediumKind;
use crate::text_enum;

/// A post that went out on one channel, with how it did: one of these per channel a publication
/// went out on, so a publication on LinkedIn and Bluesky is two.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// Publora's post group id: the publication's.
    pub publication_id: String,
    /// The publication's text, one for every channel.
    pub content: String,
    /// The channel, as the org's channels name it: "linkedin-Tz9W5i6ZYG".
    pub channel: String,
    /// When it went out, in milliseconds.
    pub at: i64,
    pub format: Format,
    /// Its content tags' names.
    pub tags: Vec<String>,
    /// Whether it was drafted from a ref (learned from another's post).
    pub from_ref: bool,
    pub metrics: Metrics,
}

impl Measured {
    /// What people did on it: its reactions, comments, reposts and quotes, each where counted.
    /// Saves are left out, as no one sees them.
    ///
    /// reactions 36, comments 6, reposts 4, quotes none → 36 + 6 + 4 = 46.
    pub fn interactions(&self) -> u64 {
        let Metrics {
            reactions,
            comments,
            reposts,
            quotes,
            ..
        } = self.metrics;
        [reactions, comments, reposts, quotes]
            .into_iter()
            .flatten()
            .sum()
    }

    /// Its interaction rate: its interactions over its impressions; none without impressions
    /// (Mastodon and Bluesky count none) or with none yet.
    ///
    /// | impressions | interactions | rate                  |
    /// | ----------- | ------------ | --------------------- |
    /// | 1,200       | 46           | 46 / 1,200 = 0.0383   |
    /// | 0           | 0            | none                  |
    /// | none        | 49           | none                  |
    pub fn rate(&self) -> Option<f64> {
        rate_of(self.interactions(), self.metrics.impressions?)
    }

    /// When it went out, in `zone`; none for a moment the zone can't place.
    pub fn local<Tz: TimeZone>(&self, zone: &Tz) -> Option<DateTime<Tz>> {
        zone.timestamp_millis_opt(self.at).single()
    }
}

/// `interactions` over `impressions`; none for no impressions.
///
/// 46 over 1,200 → 0.0383; 3 over 0 → none.
pub fn rate_of(interactions: u64, impressions: u64) -> Option<f64> {
    if impressions == 0 {
        return None;
    }
    Some(interactions as f64 / impressions as f64)
}

/// What a post carried, as "what works" compares them: its text alone, or its files' kind. One
/// with several kinds goes by the one that shows most: a video over a document over an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Format {
    Text,
    Image,
    Video,
    Document,
}

text_enum!(Format {
    Text => "text",
    Image => "image",
    Video => "video",
    Document => "document",
});

impl Format {
    /// The format of a post carrying files of `kinds`.
    ///
    /// | kinds            | format     |
    /// | ---------------- | ---------- |
    /// | none             | `text`     |
    /// | image, image     | `image`    |
    /// | image, document  | `document` |
    /// | document, video  | `video`    |
    pub fn of(kinds: &[MediumKind]) -> Format {
        if kinds.contains(&MediumKind::Video) {
            return Format::Video;
        }
        if kinds.contains(&MediumKind::Document) {
            return Format::Document;
        }
        if kinds.contains(&MediumKind::Image) {
            return Format::Image;
        }
        Format::Text
    }
}

/// The middle of `values`, or the mean of the two middle ones for an even count; none for none.
///
/// | values               | median                    |
/// | -------------------- | ------------------------- |
/// | 4.1%, 5.0%, 3.2%     | 4.1%                      |
/// | 6.0%, 2.0%, 2.5%     | 2.5%                      |
/// | 1%, 2%, 3%, 10%      | (2% + 3%) / 2 = 2.5%      |
/// | none                 | none                      |
pub fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        count if count % 2 == 1 => values.get(middle).copied(),
        _ => Some((values.get(middle - 1)? + values.get(middle)?) / 2.0),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A post on `channel` at `at`, with `impressions` and `interactions` (all reactions), as
    /// text, untagged, the org's own.
    pub(crate) fn post(
        id: &str,
        channel: &str,
        at: i64,
        impressions: Option<u64>,
        interactions: u64,
    ) -> Measured {
        Measured {
            publication_id: id.to_string(),
            content: format!("Post {id}"),
            channel: channel.to_string(),
            at,
            format: Format::Text,
            tags: Vec::new(),
            from_ref: false,
            metrics: Metrics {
                impressions,
                reactions: Some(interactions),
                ..Metrics::default()
            },
        }
    }

    // Interactions add what is counted; the rate needs impressions.
    #[test]
    fn reads_interactions_and_their_rate() {
        let mut counted = post("p", "linkedin-a", 0, Some(1_200), 36);
        counted.metrics.comments = Some(6);
        counted.metrics.reposts = Some(4);
        counted.metrics.saves = Some(9);
        assert_eq!(counted.interactions(), 46);
        assert!((counted.rate().unwrap() - 46.0 / 1_200.0).abs() < 1e-12);
        assert_eq!(post("p", "bluesky-a", 0, None, 49).rate(), None);
        assert_eq!(post("p", "linkedin-a", 0, Some(0), 0).rate(), None);
    }

    // A post with files goes by the kind that shows most.
    #[test]
    fn reads_a_posts_format() {
        assert_eq!(Format::of(&[]), Format::Text);
        assert_eq!(
            Format::of(&[MediumKind::Image, MediumKind::Image]),
            Format::Image
        );
        assert_eq!(
            Format::of(&[MediumKind::Image, MediumKind::Document]),
            Format::Document
        );
        assert_eq!(
            Format::of(&[MediumKind::Document, MediumKind::Video]),
            Format::Video
        );
    }

    // The plan's example: Tuesdays' 4.1% beats Thursdays' 2.5%.
    #[test]
    fn takes_the_median() {
        assert_eq!(median(vec![0.041, 0.050, 0.032]), Some(0.041));
        assert_eq!(median(vec![0.060, 0.020, 0.025]), Some(0.025));
        let even = median(vec![0.01, 0.02, 0.03, 0.10]).unwrap();
        assert!((even - 0.025).abs() < 1e-12, "{even}");
        assert_eq!(median(Vec::new()), None);
    }
}
