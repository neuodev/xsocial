import { describe, expect, it } from "vitest";

import type { Tag } from "@/api";
import { moved, ranked, unranked } from "@/components/settings/priority";

function tag(name: string, priority: number | null): Tag {
	return { id: name.toLowerCase(), name, description: `About ${name}.`, priority, createdAt: 1 };
}

const tags = [tag("Event", null), tag("Hiring", 1), tag("Funding", 0), tag("Job post", null)];

describe("ranked", () => {
	it("lists the ranked tags, the highest first", () => {
		expect(ranked(tags).map((each) => each.name)).toEqual(["Funding", "Hiring"]);
	});
});

describe("unranked", () => {
	it("lists the others in the order they were added", () => {
		expect(unranked(tags).map((each) => each.name)).toEqual(["Event", "Job post"]);
	});
});

describe("moved", () => {
	it.each([
		[1, -1, ["b", "a", "c"]],
		[1, 1, ["a", "c", "b"]],
		[0, -1, ["a", "b", "c"]],
		[2, 1, ["a", "b", "c"]],
	] as const)("moves the tag at %d by %d", (place, by, expected) => {
		expect(moved(["a", "b", "c"], place, by)).toEqual(expected);
	});
});
