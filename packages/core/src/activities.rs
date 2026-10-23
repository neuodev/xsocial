//! An activity: one post, comment or reaction of a lead, as a scrape collected it.

use crate::text_enum;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// They published or reposted it.
    Post,
    /// They commented on someone's post.
    Comment,
    /// They reacted to someone's post.
    Reaction,
}

text_enum!(Kind {
    Post => "post",
    Comment => "comment",
    Reaction => "reaction",
});

/// How much an activity matters to the user, as Claude judges it with its proposal from what the
/// user described for each level in Settings (the desktop's src/engagement.rs). Declared from the
/// most to the least, the order the review lists them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Importance {
    High,
    /// Also what fits neither high nor low.
    Medium,
    Low,
}

text_enum!(Importance {
    High => "high",
    Medium => "medium",
    Low => "low",
});

impl Importance {
    /// Every level, from the most to the least.
    pub const ALL: [Self; 3] = [Self::High, Self::Medium, Self::Low];
}
