import { LeadIdSchema, NoteIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Note } from "@/api";
import { noted, pendingNote } from "@/components/leads/noted";

/** The lead jane, every note here is on. */
const JANE = LeadIdSchema.parse("jane");

/** A note on the lead jane, saying `text`, made at time 1. */
function note(id: string, text: string): Note {
	return { id: NoteIdSchema.parse(id), leadId: JANE, text, createdAt: 1 };
}

describe("noted", () => {
	it("lists a note added last", () => {
		const added = note("b", "Short");
		expect(noted([note("a", "Arabic")], { kind: "added", note: added })).toEqual([
			note("a", "Arabic"),
			added,
		]);
	});

	it("keeps a note edited in its place, with its new text", () => {
		const notes = [note("a", "Arabic"), note("b", "Short")];
		expect(noted(notes, { kind: "edited", id: "a", text: "Egyptian" })).toEqual([
			note("a", "Egyptian"),
			note("b", "Short"),
		]);
	});

	it("leaves a note removed out", () => {
		const notes = [note("a", "Arabic"), note("b", "Short")];
		expect(noted(notes, { kind: "removed", id: "a" })).toEqual([note("b", "Short")]);
	});
});

describe("pendingNote", () => {
	it("stands in under a pending id until the reload", () => {
		expect(pendingNote({ leadId: JANE, text: "Short", at: 5 })).toEqual({
			id: "pending:5",
			leadId: "jane",
			text: "Short",
			createdAt: 5,
		});
	});
});
