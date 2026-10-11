import { describe, expect, it } from "vitest";

import type { Lead } from "@/api";
import { allToggled, matches, pickedAmong, toggled } from "@/components/leads/filter";

const lead = (id: string, name: string | null, slug: string): Lead => ({
	id,
	linkedinUrl: `https://www.linkedin.com/in/${slug}`,
	name,
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
});

const jane = {
	...lead("a", "Jane Doe", "jane-doe-42"),
	headline: "Recruiter at Acme",
	location: "Cairo, Egypt",
};
const sam = lead("b", null, "sam-smith");
const kim = lead("c", "Kim Lee", "kim-lee");

describe("matches", () => {
	it.each([
		["", true],
		["   ", true],
		["jane", true],
		["DOE jane", true],
		["doe-42", true],
		["recruiter cairo", true],
		["jane smith", false],
		["kim", false],
	])("Jane Doe with %j → %s", (query, expected) => {
		expect(matches(jane, query)).toBe(expected);
	});

	it("finds a lead not named yet by their slug", () => {
		expect(matches(sam, "smith")).toBe(true);
	});
});

describe("toggled", () => {
	it("picks a lead that was not picked, and drops one that was", () => {
		expect(toggled(new Set(["a"]), "b")).toEqual(new Set(["a", "b"]));
		expect(toggled(new Set(["a"]), "a")).toEqual(new Set());
	});
});

describe("pickedAmong", () => {
	it("counts only the picked leads the search shows", () => {
		expect(pickedAmong([jane, sam], new Set(["b", "c"]))).toEqual([sam]);
	});
});

describe("allToggled", () => {
	it("picks every lead shown when some are not picked", () => {
		expect(allToggled([jane, sam], new Set())).toEqual(new Set(["a", "b"]));
		expect(allToggled([jane, sam], new Set(["a"]))).toEqual(new Set(["a", "b"]));
	});

	it("drops the leads shown when all are picked, keeping those the search hides", () => {
		expect(allToggled([jane, sam], new Set(["a", "b", "c"]))).toEqual(new Set(["c"]));
	});

	it("leaves the selection be when nothing is shown", () => {
		expect(allToggled([], new Set([kim.id]))).toEqual(new Set(["c"]));
	});
});
