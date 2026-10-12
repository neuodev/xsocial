import { describe, expect, it } from "vitest";

import { SuggestionSchema } from "@/api";

// The suggestion is closed, as the app sends it (`Suggestion` in
// src-tauri/src/models/proposals.rs): always a reaction, one of three actions, and nothing else.
describe("SuggestionSchema", () => {
	it.each([
		[{ reaction: "celebrate", action: "none", reason: "A milestone." }],
		[{ reaction: "like", action: "repost", reason: "Useful to your audience." }],
		[{ reaction: "insightful", action: "comment", reason: "Asks a question." }],
	])("reads %j", (suggestion) => {
		expect(SuggestionSchema.parse(suggestion)).toEqual(suggestion);
	});

	it.each([
		["no reaction", { action: "repost", reason: "x" }],
		["an unknown reaction", { reaction: "wow", action: "none", reason: "x" }],
		["the old react action", { reaction: "like", action: "react", reason: "x" }],
		["an unknown action", { reaction: "like", action: "share", reason: "x" }],
		["an extra field", { reaction: "like", action: "comment", reason: "x", note: "y" }],
		["no reason", { reaction: "like", action: "repost" }],
	])("refuses %s", (_, suggestion) => {
		expect(SuggestionSchema.safeParse(suggestion).success).toBe(false);
	});
});
