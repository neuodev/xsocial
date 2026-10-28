import { describe, expect, it } from "vitest";

import { newest } from "@/live/fresh";

// An issue as the server answers it, at `updatedAt`, in a status.
const issue = (updatedAt: number, status: string, id = "i1") => ({ id, updatedAt, status });

describe("newest", () => {
	it("shows a save's answer shared by another window, newer than what was loaded", () => {
		expect(newest(issue(1_000, "todo"), issue(5_000, "done"))).toEqual(issue(5_000, "done"));
	});

	it("shows what was loaded once it is newer: an edit from outside the room (Claude's)", () => {
		expect(newest(issue(9_000, "canceled"), issue(5_000, "done"))).toEqual(
			issue(9_000, "canceled"),
		);
	});

	it("keeps what was loaded on a tie, and with nothing shared", () => {
		expect(newest(issue(5_000, "todo"), issue(5_000, "done"))).toEqual(issue(5_000, "todo"));
		expect(newest(issue(5_000, "todo"), null)).toEqual(issue(5_000, "todo"));
	});

	it("never shows another item's answer (the page moved on to the next issue)", () => {
		expect(newest(issue(1_000, "todo", "i2"), issue(5_000, "done", "i1"))).toEqual(
			issue(1_000, "todo", "i2"),
		);
	});
});
