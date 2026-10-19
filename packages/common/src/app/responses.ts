import { z } from "zod";

import { REACTIONS } from "@/app/enums";

// What someone did in answer to one of the user's comments on a lead's post or comment, as
// LinkedIn's notifications told the Chrome extension: reacted to it, or replied to it. As the
// desktop app answers it, to the window and through MCP alike; mirrors `Response` in
// src-tauri/src/models/responses.rs. What it is sits beside its other fields, tagged by its part:
//
//   { part: "reaction", reaction: "like", by: { name: "Jane Doe", url: "…/in/jane-doe" }, … }
//   { part: "reaction", reaction: null, … }          ← "Jane Doe and 1 other reacted…"
//   { part: "reply", text: "Thanks!", urn: "urn:li:comment:(ugcPost:7516,7517)", byLead: true, … }
const fields = {
	id: z.string(),
	// The user's comment it answers.
	engagementId: z.string(),
	// Who made it, with their profile when the notification linked one.
	by: z.strictObject({ name: z.string(), url: z.string().nullable() }),
	// Whether the lead made it.
	byLead: z.boolean(),
	// About when it was made on LinkedIn, as the notification told it ("1d" ago).
	madeAt: z.int(),
	createdAt: z.int(),
};

export const ResponseSchema = z.discriminatedUnion("part", [
	z.strictObject({
		...fields,
		part: z.literal("reaction"),
		reaction: z.enum(REACTIONS).nullable(),
	}),
	z.strictObject({ ...fields, part: z.literal("reply"), text: z.string(), urn: z.string() }),
]);

export type Response = z.infer<typeof ResponseSchema>;
