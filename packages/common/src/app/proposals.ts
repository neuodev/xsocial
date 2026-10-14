import { z } from "zod";

import { ActivitySchema } from "@/app/activities";
import { MAKERS, PROPOSAL_STATUSES, REACTIONS, type Reaction } from "@/app/enums";

// An engagement proposal as the desktop app answers it, to the window and through MCP alike;
// mirrors src-tauri/src/models/proposals/.

// One way to engage that Claude proposed: a comment, or a reply.
export const ChoiceSchema = z.strictObject({
	id: z.string(),
	// 1 to 3, in Claude's order.
	position: z.int(),
	text: z.string(),
	// Claude's one-line reason for it.
	reason: z.string(),
	// Claude's pick, shown as "MY PICK"; exactly one choice of a proposal has it.
	pick: z.boolean(),
});

export type Choice = z.infer<typeof ChoiceSchema>;

// What Xsocial suggests doing with a post, and why: always a reaction, then "none" more, a
// "repost" or a "comment". Mirrors `Suggestion` in src-tauri/src/models/proposals/suggestion.rs:
//
//   { reaction: "celebrate", action: "none", reason: "A milestone to cheer." }
//   { reaction: "like", action: "repost", reason: "Useful to your audience." }
//   { reaction: "insightful", action: "comment", reason: "Asks a question you can answer." }
export const SuggestionSchema = z.strictObject({
	reaction: z.enum(REACTIONS),
	action: z.enum(["none", "repost", "comment"]),
	reason: z.string(),
});

export type Suggestion = z.infer<typeof SuggestionSchema>;

// What the user made by hand on LinkedIn, tagged by its part; mirrors `ByHand` in
// src-tauri/src/models/proposals/hand.rs:
//
//   { part: "reaction", reaction: "celebrate" }
//   { part: "repost", urn: null }
//   { part: "comment", text: "Well said!", urn: "urn:li:comment:(…)" }
//   { part: "unreaction" }
export type ByHand =
	| { part: "reaction"; reaction: Reaction }
	| { part: "unreaction" }
	| { part: "repost"; urn: string | null }
	| { part: "comment"; text: string; urn: string | null };

export const ProposalSchema = z.strictObject({
	id: z.string(),
	activityId: z.string(),
	// A comment on the lead's post, or a reply to the lead's comment.
	kind: z.enum(["comment", "reply"]),
	status: z.enum(PROPOSAL_STATUSES),
	// Empty until Claude has written them, and for a post the user or Claude chose not to
	// comment on: approving it then sends no comment.
	choices: z.array(ChoiceSchema),
	// What Xsocial suggests doing with a post; null for a reply, and for a proposal written
	// before it suggested one.
	suggestion: SuggestionSchema.nullable(),
	// What approving it will do to the post: the suggestion's reaction and repost, as the user
	// left them. Null and false for a reply.
	plannedReaction: z.enum(REACTIONS).nullable(),
	plannedRepost: z.boolean(),
	// When the reaction and the repost are due: once approved, or before that when the user lets
	// the app make them on its own (Settings); cleared once made.
	reactionDueAt: z.int().nullable(),
	repostDueAt: z.int().nullable(),
	// The comment: the approved choice as the user left it and when it is due, set once
	// approved, or what the user wrote by hand; when it was published, and who made it. A
	// comment made by hand has no URN when the user marked it done themselves.
	text: z.string().nullable(),
	scheduledAt: z.int().nullable(),
	publishedAt: z.int().nullable(),
	linkedinUrn: z.string().nullable(),
	commentedBy: z.enum(MAKERS).nullable(),
	// The reaction given to the post, when and by whom, and when it was reposted, by whom.
	reaction: z.enum(REACTIONS).nullable(),
	reactedAt: z.int().nullable(),
	reactedBy: z.enum(MAKERS).nullable(),
	repostedAt: z.int().nullable(),
	repostedBy: z.enum(MAKERS).nullable(),
	error: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Proposal = z.infer<typeof ProposalSchema>;

// A proposal with the activity it answers; mirrors `ProposalCard` in src-tauri/src/state.rs.
export const ProposalCardSchema = z.strictObject({
	proposal: ProposalSchema,
	// The activity it answers; null only if it was deleted, which the app never does.
	activity: ActivitySchema.nullable(),
});

export type ProposalCard = z.infer<typeof ProposalCardSchema>;
