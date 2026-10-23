//! How active a lead is, from its latest post: the tier a run checks it in, stored on each of its
//! scrapes. The order leads are checked and listed in stays on the desktop (src/priority.rs) for
//! now.

use crate::text_enum;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A lead whose latest post is at most this old is active.
pub const ACTIVE_MS: i64 = 14 * DAY_MS;

/// A lead whose latest post is older than this is dormant; between the two, quiet. Also how far
/// back a lead's posts count for its importance and tags.
pub const DORMANT_MS: i64 = 60 * DAY_MS;

/// How active a lead is, from its latest post. Declared in the order a run checks them. Stored
/// on each scrape (`scrapes.tier`) and sent as kebab-case text: "fresh", "active", …
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Nothing known yet: no post collected and its latest never looked up. First, as one check
    /// (its latest post of the last [`DORMANT_MS`], $0.00205 at most) tells which tier it belongs
    /// to.
    Fresh,
    /// Posted within [`ACTIVE_MS`].
    Active,
    /// Posted within [`DORMANT_MS`], but not within [`ACTIVE_MS`].
    Quiet,
    /// No post within [`DORMANT_MS`], or none ever.
    Dormant,
}

text_enum!(Tier {
    Fresh => "fresh",
    Active => "active",
    Quiet => "quiet",
    Dormant => "dormant",
});

impl Tier {
    /// Every tier, in the order a run checks them.
    pub const ALL: [Tier; 4] = [Tier::Fresh, Tier::Active, Tier::Quiet, Tier::Dormant];
}
