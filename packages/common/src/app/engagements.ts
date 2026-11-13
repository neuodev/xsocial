import { z } from "zod";

import { ENGAGEMENT_SOURCES, REACTIONS } from "@/app/enums";
import { ActivityIdSchema } from "@/ids";

// One thing done on LinkedIn on a lead's post or comment, as the desktop app answers it, to the
// window and through MCP alike; mirrors `Engagement` in src-tauri/src/models/engagements.rs. What
// it is sits beside its other fields, tagged by its part:
//
//   { part: "reaction", reaction: "like", source: "extension", undoneAt: null, … }
//   { part: "repost", linkedinUrn: "urn:li:share:7", source: "schedule", … }
//   { part: "comment", text: "Well said!", source: "manual", … }
const fields = {
	id: z.string(),
	// The lead's post or comment it is on.
	activityId: ActivityIdSchema,
	// The post or comment it made on LinkedIn, when known (always through Publora but for a
	// reaction).
	linkedinUrn: z.string().nullable(),
	source: z.enum(ENGAGEMENT_SOURCES),
	// When it was done on LinkedIn.
	madeAt: z.int(),
	// When a reaction was taken back; null while it stands, and for anything else.
	undoneAt: z.int().nullable(),
	createdAt: z.int(),
};

export const EngagementSchema = z.discriminatedUnion("part", [
	z.strictObject({ ...fields, part: z.literal("reaction"), reaction: z.enum(REACTIONS) }),
	z.strictObject({ ...fields, part: z.literal("repost") }),
	z.strictObject({ ...fields, part: z.literal("comment"), text: z.string() }),
]);

export type Engagement = z.infer<typeof EngagementSchema>;
