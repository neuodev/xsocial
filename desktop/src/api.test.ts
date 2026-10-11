import { describe, expect, it } from "vitest";

import { SuggestionSchema } from "@/api";

// The suggestion is a strict union, as the app sends it (`Suggestion` in
// src-tauri/src/models/proposals.rs): each action's shape and nothing else.
describe("SuggestionSchema", () => {
	it.each([
		[{ action: "react", reaction: "celebrate", reason: "A milestone." }],
		[{ action: "repost", reason: "Useful to your audience." }],
		[{ action: "comment", reason: "Asks a question." }],
	])("reads %j", (suggestion) => {
		expect(SuggestionSchema.parse(suggestion)).toEqual(suggestion);
	});

	it.each([
		["a reaction off react", { action: "repost", reaction: "like", reason: "x" }],
		["react without a reaction", { action: "react", reason: "x" }],
		["an unknown reaction", { action: "react", reaction: "wow", reason: "x" }],
		["an unknown action", { action: "share", reason: "x" }],
		["an extra field", { action: "comment", reason: "x", note: "y" }],
		["no reason", { action: "repost" }],
	])("refuses %s", (_, suggestion) => {
		expect(SuggestionSchema.safeParse(suggestion).success).toBe(false);
	});
});
