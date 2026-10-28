import { z } from "zod";

// What an agent's edit tool answers (`Edited`, packages/core/src/edits.rs): the changes it made
// to a text, each a hunk, the lines it touched with a little around them, for the agent's panel
// to show as a diff (packages/ui/src/agent/diff.tsx), never the text again.
//
//   { hunks: [{ line: 2, lines: [{ kind: "same", text: "We remind them to" },
//                                { kind: "removed", text: "start them." },
//                                { kind: "added", text: "start and submit." }] }] }

// A line of a hunk: around the change, taken out, or put in.
const HunkLineSchema = z.strictObject({
	kind: z.enum(["same", "removed", "added"]),
	text: z.string(),
});
export type HunkLine = z.infer<typeof HunkLineSchema>;

// A change: the line it starts at (from 1, in the text before), and its lines.
const HunkSchema = z.strictObject({ line: z.number(), lines: z.array(HunkLineSchema) });
export type Hunk = z.infer<typeof HunkSchema>;

export const EditedSchema = z.strictObject({ hunks: z.array(HunkSchema) });
export type Edited = z.infer<typeof EditedSchema>;
