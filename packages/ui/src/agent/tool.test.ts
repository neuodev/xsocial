import { describe, expect, it } from "vitest";

import { buildCall, parseEdited } from "@/agent/tool";

describe("a tool call, opened", () => {
	it("shows what it was given and returned as one object, its JSON read", () => {
		expect(
			buildCall({
				toolInput: { status: "published" },
				toolOutput: '{"publications":[],"next":null}',
				toolStatus: "done",
			}),
		).toEqual({ input: { status: "published" }, output: { publications: [], next: null } });
	});

	it("shows what a failed call returned as its error, its text as it is", () => {
		expect(
			buildCall({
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
			buildCall({ toolInput: {}, toolOutput: '{"error":"Not found."}', toolStatus: "failed" }),
		).toEqual({ input: {}, error: { error: "Not found." } });
	});

	it("shows neither while the tool runs", () => {
		expect(buildCall({ toolInput: {}, toolOutput: null, toolStatus: "running" })).toEqual({
			input: {},
		});
	});
});

describe("an edit tool's changes", () => {
	// edit_issue's answer, as core's `Edited` writes it.
	const editAnswer = JSON.stringify({
		hunks: [
			{
				line: 2,
				lines: [
					{ kind: "same", text: "We remind them to" },
					{ kind: "removed", text: "start them." },
					{ kind: "added", text: "start and submit." },
				],
			},
		],
	});

	it("reads the hunks of an edit that is done", () => {
		const edited = parseEdited({ toolOutput: editAnswer, toolStatus: "done" });
		expect(edited?.hunks.at(0)?.lines.map((line) => line.kind)).toEqual([
			"same",
			"removed",
			"added",
		]);
	});

	it("reads none from another tool's answer, a failure, or a call running", () => {
		expect(parseEdited({ toolOutput: '{"id":"i1","title":"Hi"}', toolStatus: "done" })).toBeNull();
		expect(
			parseEdited({ toolOutput: "Edit 1's old text isn't in it", toolStatus: "failed" }),
		).toBeNull();
		expect(parseEdited({ toolOutput: null, toolStatus: "running" })).toBeNull();
	});
});
