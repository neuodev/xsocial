import { describe, expect, it } from "vitest";

import { callOf } from "@/agent/tool";

describe("a tool call, opened", () => {
	it("shows what it was given and returned as one object, its JSON read", () => {
		expect(
			callOf({ toolInput: { status: "published" }, toolOutput: '{"publications":[],"next":null}' }),
		).toEqual({ input: { status: "published" }, output: { publications: [], next: null } });
	});

	it("keeps an error as its text", () => {
		expect(callOf({ toolInput: { proposalId: "p1" }, toolOutput: "no such proposal" })).toEqual({
			input: { proposalId: "p1" },
			output: "no such proposal",
		});
	});

	it("shows no output while the tool runs", () => {
		expect(callOf({ toolInput: {}, toolOutput: null })).toEqual({ input: {} });
	});
});
