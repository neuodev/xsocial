import { describe, expect, it } from "vitest";

import { found, PLACES } from "@/components/spotlight/places";

const ids = (typed: string) => found(PLACES, typed).map((place) => place.id);

describe("PLACES", () => {
	it("lists each screen, then its pages, then their views, named with what they are in", () => {
		expect(PLACES.slice(1, 6).map((place) => place.id)).toEqual([
			"leads",
			"leads/companies",
			"leads/activities",
			"leads/activities/review",
			"leads/activities/writing",
		]);
		const review = PLACES.find((place) => place.id === "leads/activities/review");
		expect(review).toMatchObject({ title: "To review", detail: "Activities", view: "review" });
		const ideas = PLACES.find((place) => place.id === "content/ideas");
		expect(ideas).toMatchObject({ title: "Ideas", detail: "Content", page: "ideas" });
	});
});

describe("found", () => {
	it("finds every place for nothing typed", () => {
		expect(found(PLACES, "  ")).toHaveLength(PLACES.length);
	});

	it("finds the places holding every word, whatever their case", () => {
		expect(ids("IDE")).toEqual(["content/ideas"]);
		expect(ids("set ai")).toEqual(["settings/ai"]);
		expect(ids("zzz")).toEqual([]);
	});

	it("puts a name starting with the first word first, then a screen's pages", () => {
		const content = ids("content");
		expect(content.at(0)).toBe("content");
		expect(content).toContain("content/refs");
		expect(ids("pub").slice(0, 2)).toEqual(["leads/schedules/published", "content/published"]);
	});
});
