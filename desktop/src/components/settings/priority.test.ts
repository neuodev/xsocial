import { describe, expect, it } from "vitest";

import type { Tag } from "@/api";
import { moved, ranked, rankedAs, unranked } from "@/components/settings/priority";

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

describe("rankedAs", () => {
	// Each tag's name and priority, as the list shows them once ranked `ids`.
	function after(ids: string[]) {
		const shown = rankedAs({ state: "ready", data: tags }, ids);
		if (shown.state !== "ready") throw new Error("the tags should stay loaded");
		return shown.data.map((each) => [each.name, each.priority]);
	}

	it("gives each ranked tag its place, and the others none", () => {
		expect(after(["hiring", "event"])).toEqual([
			["Event", 1],
			["Hiring", 0],
			["Funding", null],
			["Job post", null],
		]);
	});

	it("gives the same tags applied to its own answer again", () => {
		const once = rankedAs({ state: "ready", data: tags }, ["funding"]);
		expect(rankedAs(once, ["funding"])).toEqual(once);
	});

	it("leaves the tags alone while they load", () => {
		expect(rankedAs({ state: "loading" }, ["funding"])).toEqual({ state: "loading" });
	});
});
