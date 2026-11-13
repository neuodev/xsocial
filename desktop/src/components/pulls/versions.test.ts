import { RepositoryIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Diff } from "@/api";
import { builtOf, pickedOf, versionName } from "@/components/pulls/versions";

function diff(id: string, status: Diff["status"], headSha: string): Diff {
	return {
		id,
		repositoryId: RepositoryIdSchema.parse("r1"),
		number: 73,
		headSha,
		baseSha: "1d5fe91",
		status,
		startedBy: "jane",
		leasedOn: null,
		heardAt: null,
		leaseUntil: null,
		attempts: 1,
		layers: [],
		groups: null,
		files: 3,
		truncated: false,
		error: null,
		supersededBy: null,
		createdAt: 0,
		updatedAt: 0,
	};
}

// Newest first: one under way at a new push, the one built before it, a superseded and a failed.
const diffs = [
	diff("d4", "building", "aaaaaaa1"),
	diff("d3", "built", "9f3c1d2ff"),
	diff("d2", "superseded", "8888888"),
	diff("d1", "built", "1d5fe91aa"),
	diff("d0", "failed", "7777777"),
];

describe("versions", () => {
	it("offers only the built orders, newest first", () => {
		expect(builtOf(diffs).map((one) => one.id)).toEqual(["d3", "d1"]);
	});

	it("reads the one chosen while it is built, none otherwise", () => {
		expect(pickedOf(diffs, "d1")?.id).toBe("d1");
		expect(pickedOf(diffs, "d2")).toBeNull();
		expect(pickedOf(diffs, "gone")).toBeNull();
		expect(pickedOf(diffs, null)).toBeNull();
	});

	it("names an order by its commit and age, the newest latest", () => {
		const now = 5 * 60_000;
		expect(versionName(diff("d3", "built", "9f3c1d2ff"), { latest: true, now })).toBe(
			"9f3c1d2 · 5 min. ago · latest",
		);
		expect(versionName(diff("d1", "built", "1d5fe91aa"), { latest: false, now })).toBe(
			"1d5fe91 · 5 min. ago",
		);
	});
});
