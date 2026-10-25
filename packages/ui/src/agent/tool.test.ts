import { describe, expect, it } from "vitest";

import { callOf } from "@/agent/tool";

describe("a tool call, opened", () => {
	it("shows what it was given and returned as one object, its JSON read", () => {
		expect(
			callOf({
				toolInput: { status: "published" },
				toolOutput: '{"publications":[],"next":null}',
				toolStatus: "done",
			}),
		).toEqual({ input: { status: "published" }, output: { publications: [], next: null } });
	});

	it("shows what a failed call returned as its error, its text as it is", () => {
		expect(
			callOf({
				toolInput: { positioning: { category: "x".repeat(61) } },
				toolOutput: "The category is at most 60 characters.",
				toolStatus: "failed",
			}),
		).toEqual({
			input: { positioning: { category: "x".repeat(61) } },
			error: "The category is at most 60 characters.",
		});
	});

	it("reads a failed call's JSON error too", () => {
		expect(
			callOf({ toolInput: {}, toolOutput: '{"error":"Not found."}', toolStatus: "failed" }),
		).toEqual({ input: {}, error: { error: "Not found." } });
	});

	it("shows neither while the tool runs", () => {
		expect(callOf({ toolInput: {}, toolOutput: null, toolStatus: "running" })).toEqual({
			input: {},
		});
	});
});
