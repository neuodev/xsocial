import { describe, expect, it } from "vitest";

import { savedOf } from "@/components/settings/logs";

describe("savedOf", () => {
	it("says how many entries were saved, and to which file", () => {
		const path = "/Users/jane/Desktop/Xsocial logs 2026-10-26.jsonl";
		expect(savedOf({ path, entries: 12 })).toBe(
			"Saved 12 entries to Xsocial logs 2026-10-26.jsonl.",
		);
		expect(savedOf({ path, entries: 1 })).toBe("Saved 1 entry to Xsocial logs 2026-10-26.jsonl.");
		expect(savedOf({ path: "C:\\Users\\jane\\logs.jsonl", entries: 0 })).toBe(
			"Saved the log to logs.jsonl: nothing went wrong this week.",
		);
	});
});
