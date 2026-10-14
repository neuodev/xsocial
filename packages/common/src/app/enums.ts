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

// Where a proposal stands; mirrors `Status` in src-tauri/src/models/proposals/kinds.rs.
export const PROPOSAL_STATUSES = [
	"writing",
	"proposed",
	"declined",
	"queued",
	"published",
	"failed",
] as const;
export type ProposalStatus = (typeof PROPOSAL_STATUSES)[number];

// Who made a part of a proposal on LinkedIn: the app through Publora, or the user by hand, which
// the app only recorded. Mirrors `Maker` in src-tauri/src/models/proposals/kinds.rs.
export const MAKERS = ["publora", "user"] as const;
export type Maker = (typeof MAKERS)[number];
