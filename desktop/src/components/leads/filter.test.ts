import { describe, expect, it } from "vitest";

import type { Lead } from "@/api";
import {
	allToggled,
	applied,
	changed,
	pickedAmong,
	toggled,
	UNCHANGED,
} from "@/components/leads/filter";

const lead = (id: string, name: string | null, slug: string): Lead => ({
	id,
	ownerId: "omar",
	linkedinUrl: `https://www.linkedin.com/in/${slug}`,
	name,
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
	archivedAt: null,
});

const jane = lead("a", "Jane Doe", "jane-doe-42");
const sam = lead("b", null, "sam-smith");
const kim = lead("c", "Kim Lee", "kim-lee");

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

describe("applied", () => {
	it("leaves out the leads gone and shows those given as their new owner's", () => {
		const moved = changed(changed(UNCHANGED, { kind: "gone", ids: ["b"] }), {
			kind: "given",
			ids: ["c"],
			owner: "jane",
		});

		expect(applied([jane, sam, kim], moved)).toEqual([jane, { ...kim, ownerId: "jane" }]);
	});

	it("keeps the later owner of a lead given twice", () => {
		const twice = changed(changed(UNCHANGED, { kind: "given", ids: ["a"], owner: "jane" }), {
			kind: "given",
			ids: ["a"],
			owner: "lina",
		});

		expect(applied([jane], twice)).toEqual([{ ...jane, ownerId: "lina" }]);
	});

	it("shows the leads loaded as they are with no move made", () => {
		expect(applied([jane, sam], UNCHANGED)).toEqual([jane, sam]);
	});
});
