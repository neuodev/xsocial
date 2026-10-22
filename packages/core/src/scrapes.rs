//! Scrapes: one Apify actor run within a monitor run, for one lead and one source of activity.

use crate::text_enum;

/// Which of a lead's activities a scrape collects; each is a different Apify actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// What they published or reposted.
    Posts,
    /// What they commented on others' posts.
    Comments,
    /// The posts they reacted to. No longer collected (it is not in [`Source::ALL`]): kept so the
    /// scrapes of earlier runs still read, and so collecting reactions again is one line.
    Reactions,
}

text_enum!(Source {
    Posts => "posts",
    Comments => "comments",
    Reactions => "reactions",
});

impl Source {
    /// Every source a run can scrape, in order. Reactions are left out: the user does not follow
    /// them, and leaving them out saves a third of each run's Apify cost. The monitor picks its
    /// own from the settings; the tests go through every one.
    pub const ALL: [Source; 2] = [Source::Posts, Source::Comments];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Succeeded,
    Failed,
}

text_enum!(Status {
    Running => "running",
    Succeeded => "succeeded",
    Failed => "failed",
});
