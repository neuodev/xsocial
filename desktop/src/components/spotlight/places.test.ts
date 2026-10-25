import { describe, expect, it } from "vitest";

import { found, PLACES } from "@/components/spotlight/places";

const ids = (typed: string) => found(PLACES, typed).map((place) => place.id);

describe("PLACES", () => {
	it("lists each screen, then its pages, named with their screen", () => {
		expect(PLACES.slice(1, 5).map((place) => place.id)).toEqual([
			"activity",
			"activity/review",
			"activity/writing",
			"activity/feed",
		]);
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
		expect(ids("pub").slice(0, 2)).toEqual(["schedules/published", "content/published"]);
	});
});
