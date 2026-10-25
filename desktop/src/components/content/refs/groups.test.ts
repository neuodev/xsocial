import { describe, expect, it } from "vitest";

import { groupOf, groupsOf } from "@/components/content/refs/groups";

// Oct 24, 2026, 13:00, local time.
const NOW = new Date(2026, 9, 24, 13, 0);

// A moment `days` days before Oct 24, at `hour` local time.
function at(days: number, hour: number): number {
	return new Date(2026, 9, 24 - days, hour, 0).getTime();
}

describe("groupOf", () => {
	it("groups by local days before today", () => {
		expect(groupOf(at(0, 0), NOW)).toBe("Today");
		expect(groupOf(at(1, 23), NOW)).toBe("Yesterday");
		expect(groupOf(at(2, 12), NOW)).toBe("Last 7 days");
		expect(groupOf(at(6, 0), NOW)).toBe("Last 7 days");
		expect(groupOf(at(7, 12), NOW)).toBe("Last 30 days");
		expect(groupOf(at(29, 0), NOW)).toBe("Last 30 days");
		expect(groupOf(at(30, 12), NOW)).toBe("Older");
	});
});

describe("groupsOf", () => {
	it("keeps the list's order, each group once, and leaves out the empty", () => {
		const refs = [at(0, 9), at(0, 8), at(4, 12), at(40, 12)].map((createdAt) => ({ createdAt }));
		const groups = groupsOf(refs, NOW);
		expect(groups.map((group) => [group.label, group.refs.length])).toEqual([
			["Today", 2],
			["Last 7 days", 1],
			["Older", 1],
		]);
		expect(groupsOf([], NOW)).toEqual([]);
	});
});
