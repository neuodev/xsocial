import { z } from "zod";

import { ActivitySchema } from "@/app/activities";
import { EngagementSchema } from "@/app/engagements";
import { REACTIONS, SCHEDULE_STATUSES } from "@/app/enums";
import { ProposalSchema } from "@/app/proposals";
import { ResponseSchema } from "@/app/responses";
import { ProposalIdSchema, ScheduleIdSchema } from "@/ids";

// One part of an approved proposal that the app sends through Publora, as the desktop app
// answers it, to the window and through MCP alike; mirrors `Schedule` in
// src-tauri/src/models/schedules.rs. What it sends sits beside its other fields, tagged by its
// part:
//
//   { part: "reaction", reaction: "like", dueAt: …, status: "scheduled", … }
//   { part: "repost", status: "done", engagementId: "…", … }
//   { part: "comment", text: "Well said!", status: "failed", error: "Publora is down", … }
const fields = {
	id: ScheduleIdSchema,
	proposalId: ProposalIdSchema,
	// When it is to be sent.
	dueAt: z.int(),
	status: z.enum(SCHEDULE_STATUSES),
	// What sending it did on LinkedIn, once done.
	engagementId: z.string().nullable(),
	// Why sending it failed.
	error: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
};

export const ScheduleSchema = z.discriminatedUnion("part", [
	z.strictObject({ ...fields, part: z.literal("reaction"), reaction: z.enum(REACTIONS) }),
	z.strictObject({ ...fields, part: z.literal("repost") }),
	z.strictObject({ ...fields, part: z.literal("comment"), text: z.string() }),
]);

export type Schedule = z.infer<typeof ScheduleSchema>;

// A schedule with the activity it engages with; mirrors `ScheduleCard` in src-tauri/src/state.rs.
export const ScheduleCardSchema = z.strictObject({
	schedule: ScheduleSchema,
	// Null only if the activity was deleted, which the app never does.
	activity: ActivitySchema.nullable(),
});

export type ScheduleCard = z.infer<typeof ScheduleCardSchema>;

// A page of the schedules in some statuses, and the schedule the next page starts at, to pass
// back; null after the last. Mirrors `SchedulePage` in src-tauri/src/state.rs.
export const SchedulePageSchema = z.strictObject({
	schedules: z.array(ScheduleCardSchema),
	next: z.string().nullable(),
});

// A lead's activity as the user reviews it: the post or comment, what Claude proposed for it,
// what is scheduled for it, what was done on LinkedIn and what people did in answer to the
// user's comments; mirrors `ActivityCard` in src-tauri/src/state.rs.
export const ActivityCardSchema = z.strictObject({
	activity: ActivitySchema,
	// Null while Claude has proposed nothing for it.
	proposal: ProposalSchema.nullable(),
	// The earliest made first, finished ones included.
	schedules: z.array(ScheduleSchema),
	// The earliest first, a reaction taken back included (with `undoneAt`).
	engagements: z.array(EngagementSchema),
	// What people did in answer to the user's comments among the engagements, the earliest first.
	responses: z.array(ResponseSchema),
});

export type ActivityCard = z.infer<typeof ActivityCardSchema>;

// A page of activity cards, those to review or one lead's, and the activity the next page starts
// at, to pass back; null after the last. Mirrors `CardPage` in src-tauri/src/state.rs, which the
// window's commands and MCP's tools answer alike.
export const CardPageSchema = z.strictObject({
	activities: z.array(ActivityCardSchema),
	next: z.string().nullable(),
});

export type CardPage = z.infer<typeof CardPageSchema>;

// How many activities of a list are at each level of importance, the unranked ones with medium:
// those to review, or the feed's; the counts of the importance sub-tabs. Mirrors
// `ImportanceCounts` in src-tauri/src/models/activities.rs.
export const ImportanceCountsSchema = z.strictObject({
	high: z.int(),
	medium: z.int(),
	low: z.int(),
});

// How many activities wait for the user's review: `total`, and `byImportance` at each level,
// which add up to it; `snoozed`, those snoozed out of it until later; and `archived`, those
// archived out of it; each in none of the others:
// `{ total: 8, byImportance: { high: 2, medium: 5, low: 1 }, snoozed: 3, archived: 4 }`. Mirrors
// `ToReview` in src-tauri/src/state.rs: the status's `toReview`, and count_to_review's answer.
export const ToReviewSchema = z.strictObject({
	total: z.int(),
	byImportance: ImportanceCountsSchema,
	snoozed: z.int(),
	archived: z.int(),
});

export type ToReview = z.infer<typeof ToReviewSchema>;
