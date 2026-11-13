import { z } from "zod";

import { ActivitySchema } from "@/app/activities";
import { PROPOSAL_STATUSES, REACTIONS, type Reaction } from "@/app/enums";
import { ActivityIdSchema, ProposalIdSchema } from "@/ids";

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
// src-tauri/src/models/engagements.rs:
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
	id: ProposalIdSchema,
	activityId: ActivityIdSchema,
	// A comment on the lead's post, or a reply to the lead's comment.
	kind: z.enum(["comment", "reply"]),
	status: z.enum(PROPOSAL_STATUSES),
	// Empty until Claude has written them, and for a post it suggests no comment on.
	choices: z.array(ChoiceSchema),
	// What Xsocial suggests doing with a post; null for a reply, and for a proposal written
	// before it suggested one.
	suggestion: SuggestionSchema.nullable(),
	// Why writing it failed; null unless it did.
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

// A page of the proposals in one status, oldest first, and the proposal the next page starts at,
// to pass back; null after the last. Mirrors `ProposalPage` in src-tauri/src/state.rs.
export const ProposalPageSchema = z.strictObject({
	proposals: z.array(ProposalCardSchema),
	next: z.string().nullable(),
});
