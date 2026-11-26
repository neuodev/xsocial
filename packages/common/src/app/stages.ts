import { z } from "zod";

import { UserIdSchema } from "@/ids";

/**
 * Where each lead stands in the cycle from the first comment to a customer (docs/warm.md), as the
 * desktop app answers it, to the window and through MCP to the side panel alike. Each mirrors a
 * type in packages/core/src/stages/.
 */

/**
 * The stages, in the cycle's order, the two that leave it (cold, abandoned) last: the order the
 * Leads screen's filter and the preview's counts list them in. Mirrors `Stage`.
 */
export const STAGES = [
	"new",
	"warming",
	"warm",
	"invited",
	"connected",
	"messaged",
	"converted",
	"cold",
	"abandoned",
] as const;
export const StageSchema = z.enum(STAGES);
export type Stage = z.infer<typeof StageSchema>;

/** How a lead stands to a member's LinkedIn account, as a page last showed it. */
export const ConnectionStateSchema = z.enum(["connected", "invited", "not-connected"]);
export type ConnectionState = z.infer<typeof ConnectionStateSchema>;

/** Where a reading of a connection came from: the lead's page, the member, or Claude. */
export const ConnectionSourceSchema = z.enum(["page", "manual", "claude"]);
export type ConnectionSource = z.infer<typeof ConnectionSourceSchema>;

/** What only a member can say of a lead: they sent the first message, or it became a customer. */
export const MARKS = ["messaged", "converted"] as const;
export const MarkSchema = z.enum(MARKS);
export type Mark = z.infer<typeof MarkSchema>;

/** What a lead and its owner did toward each other within the stage settings' window. */
const WindowCountsSchema = z.strictObject({
	lead: z.strictObject({ replies: z.int(), reactions: z.int(), views: z.int() }),
	owner: z.strictObject({ comments: z.int(), reactions: z.int() }),
	/** When the window began, in milliseconds. */
	since: z.int(),
});

/**
 * Which part of the rule decided a lead's stage, with what it decided by (core's `Reason`):
 * `{ rule: "replied-and-returned", lead: { … }, owner: { … }, since }`.
 */
export const ReasonSchema = z.discriminatedUnion("rule", [
	z.strictObject({ rule: z.literal("archived") }),
	z.strictObject({ rule: z.literal("converted") }),
	z.strictObject({ rule: z.literal("messaged") }),
	z.strictObject({ rule: z.literal("connected") }),
	z.strictObject({ rule: z.literal("invitation-pending"), since: z.int() }),
	z.strictObject({ rule: z.literal("invitation-stale"), since: z.int() }),
	WindowCountsSchema.extend({ rule: z.literal("replied-and-returned") }),
	WindowCountsSchema.extend({ rule: z.literal("noticed-effort") }),
	z.strictObject({ rule: z.literal("unanswered"), comments: z.int(), since: z.int() }),
	WindowCountsSchema.extend({ rule: z.literal("engaged") }),
	z.strictObject({ rule: z.literal("untouched") }),
]);
export type Reason = z.infer<typeof ReasonSchema>;

/** A lead's connection with one member's account, as last read. */
export const MemberConnectionSchema = z.strictObject({
	memberId: UserIdSchema,
	state: ConnectionStateSchema,
	source: ConnectionSourceSchema,
	/** Since when it has been in this state, in milliseconds. */
	since: z.int(),
	/** When it was last read, in milliseconds. */
	seenAt: z.int(),
});
export type MemberConnection = z.infer<typeof MemberConnectionSchema>;

/** A member's mark on a lead. */
export const LeadMarkSchema = z.strictObject({
	mark: MarkSchema,
	memberId: UserIdSchema,
	createdAt: z.int(),
});
export type LeadMark = z.infer<typeof LeadMarkSchema>;

/** One move of a lead from one stage to another; `fromStage` null for its first. */
export const StageChangeSchema = z.strictObject({
	fromStage: StageSchema.nullable(),
	toStage: StageSchema,
	changedAt: z.int(),
});
export type StageChange = z.infer<typeof StageChangeSchema>;

/**
 * A lead's stage, as the app answers it (`read_lead_stage`, `get_lead_stage`): why, in one line
 * (`line`: "Replied once and reacted once after 2 comments in 30 days"), since when, each member's
 * connection with it, the marks on it and its moves between stages, the oldest first.
 */
export const LeadStageSchema = z.strictObject({
	stage: StageSchema,
	reason: ReasonSchema,
	line: z.string(),
	since: z.int(),
	computedAt: z.int(),
	connections: z.array(MemberConnectionSchema),
	marks: z.array(LeadMarkSchema),
	history: z.array(StageChangeSchema),
});
export type LeadStage = z.infer<typeof LeadStageSchema>;

/**
 * The org's stage settings, the six numbers its leads are given their stage by (core's
 * `StageRule`): `{ warm: { windowDays: 30, signals: 2, comments: 3 }, cold: { comments: 5,
 * silenceDays: 45 }, inviteDays: 30 }`.
 */
export const StageRuleSchema = z.strictObject({
	warm: z.strictObject({ windowDays: z.int(), signals: z.int(), comments: z.int() }),
	cold: z.strictObject({ comments: z.int(), silenceDays: z.int() }),
	inviteDays: z.int(),
});
export type StageRule = z.infer<typeof StageRuleSchema>;

/** How many of the org's leads each stage holds, by the saved settings and by others. */
export const StagePreviewSchema = z.strictObject({
	counts: z.array(z.strictObject({ stage: StageSchema, saved: z.int(), proposed: z.int() })),
});
export type StagePreview = z.infer<typeof StagePreviewSchema>;
