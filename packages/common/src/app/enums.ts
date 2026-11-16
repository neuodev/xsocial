// The desktop app's enums, as its answers name them, to the window and through MCP alike (the
// Chrome extension's panel). Each mirrors a Rust enum, in kebab case.

// What an activity is: a lead's post or comment. Reactions are no longer collected
// (src-tauri/src/models/scrapes.rs), so none is ever one.
export const KINDS = ["post", "comment"] as const;
export type Kind = (typeof KINDS)[number];

// LinkedIn's reactions to a post, by the names LinkedIn shows; mirrors `Reaction` in
// src-tauri/src/models/proposals/kinds.rs.
export const REACTIONS = ["like", "celebrate", "support", "love", "insightful", "funny"] as const;
export type Reaction = (typeof REACTIONS)[number];

// The parts of an engagement on a post: a reaction, a repost, a comment, in the order they go out
// when approved together. Mirrors `Part` in packages/core/src/engagements.rs.
export const ENGAGEMENT_PARTS = ["reaction", "repost", "comment"] as const;
export type EngagementPart = (typeof ENGAGEMENT_PARTS)[number];

// How much an activity matters to the user, as Claude ranked it from what the user said each
// level means, from the most to the least. Mirrors `Importance` in
// src-tauri/src/models/activities.rs.
export const IMPORTANCES = ["high", "medium", "low"] as const;
export type Importance = (typeof IMPORTANCES)[number];

// Where writing a proposal stands: being written, written, or failed to be written. Nothing the
// user does changes it. Mirrors `Status` in src-tauri/src/models/proposals/kinds.rs.
export const PROPOSAL_STATUSES = ["writing", "written", "failed"] as const;
export type ProposalStatus = (typeof PROPOSAL_STATUSES)[number];

// Where the app learned of an engagement: it made it through Publora (`schedule`), or the user
// made it on LinkedIn and the Chrome extension saw it, Claude recorded it, or they marked it done
// themselves (`manual`). Mirrors `Source` in src-tauri/src/models/engagements.rs.
export const ENGAGEMENT_SOURCES = ["schedule", "extension", "claude", "manual"] as const;
export type EngagementSource = (typeof ENGAGEMENT_SOURCES)[number];

// Where a schedule stands: waiting for its time, being sent, sent (as its engagement), failed
// (with why), or cancelled (never to be sent). Mirrors `Status` in
// src-tauri/src/models/schedules.rs.
export const SCHEDULE_STATUSES = ["scheduled", "sending", "done", "failed", "cancelled"] as const;
export type ScheduleStatus = (typeof SCHEDULE_STATUSES)[number];

// The platforms a channel can be on, by the names Publora's ids start with: X is `twitter`.
// Mirrors `Platform` in packages/core/src/channels.rs.
export const PLATFORMS = [
	"linkedin",
	"twitter",
	"threads",
	"bluesky",
	"mastodon",
	"instagram",
	"facebook",
	"tiktok",
	"youtube",
	"pinterest",
	"telegram",
] as const;
export type Platform = (typeof PLATFORMS)[number];
