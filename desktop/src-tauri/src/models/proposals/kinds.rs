//! The enums a proposal is made of, each stored as its lower kebab-case text
//! ([`text_enum!`]): `Kind::Reply` is `"reply"` in the database, in JSON and for MCP.

use crate::models::text_enum;

/// What the proposal answers, and so how it engages with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The lead's post, which gets a reaction, then maybe a repost or a comment on it.
    Comment,
    /// The lead's comment, which gets a reply, and nothing else.
    Reply,
}

text_enum!(Kind {
    Comment => "comment",
    Reply => "reply",
});

/// Where a proposal stands; see the life drawn in the module's overview (mod.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for Claude to write it, or being written.
    Writing,
    /// Waiting for the user's review.
    Proposed,
    /// The user turned it down.
    Declined,
    /// Approved; its parts wait for their turn in the queue.
    Queued,
    /// Every part it will do is done.
    Published,
    /// Writing it, or making an approved part, failed; `error` says why.
    Failed,
}

text_enum!(Status {
    Writing => "writing",
    Proposed => "proposed",
    Declined => "declined",
    Queued => "queued",
    Published => "published",
    Failed => "failed",
});

/// One of LinkedIn's reactions to a post, by the name LinkedIn shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Like,
    Celebrate,
    Support,
    Love,
    Insightful,
    Funny,
}

text_enum!(Reaction {
    Like => "like",
    Celebrate => "celebrate",
    Support => "support",
    Love => "love",
    Insightful => "insightful",
    Funny => "funny",
});

/// What Claude suggests doing with a lead's post beyond reacting to it, which every post gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The reaction alone: the post deserves no more.
    None,
    /// Repost it too, to show it to the user's own network.
    Repost,
    /// Comment on it too, with one of Claude's choices.
    Comment,
}

text_enum!(Action {
    None => "none",
    Repost => "repost",
    Comment => "comment",
});

/// Who made a part on LinkedIn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    /// The app, through Publora: approved in the queue, posted now, or planned on its own.
    Publora,
    /// The user themselves on LinkedIn; the app only recorded it (hand.rs).
    User,
}

text_enum!(Maker {
    Publora => "publora",
    User => "user",
});

/// One thing a proposal does on LinkedIn, scheduled and made on its own: reacting to the post,
/// reposting it, or commenting (a reply is a comment too). Declared in the order they go out
/// when approved together: the reaction, the repost, then the comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Reaction,
    Repost,
    Comment,
}

text_enum!(Part {
    Reaction => "reaction",
    Repost => "repost",
    Comment => "comment",
});
