import { describe, expect, it } from "vitest";

import { FIRST_PAGES, isPaged, opening, pagesOf, trailOf } from "@/components/navigation";

describe("navigation", () => {
	it("names the path to the page open", () => {
		const pages = { ...FIRST_PAGES, content: "refs" as const, activity: "feed" as const };
		expect(trailOf("content", pages, null)).toEqual(["Content", "Refs"]);
		expect(trailOf("activity", pages, null)).toEqual(["Activity", "Feed"]);
		expect(trailOf("settings", pages, null)).toEqual(["Settings", "Account"]);
		expect(trailOf("leads", pages, "Jane Doe")).toEqual(["Leads", "Jane Doe"]);
		expect(trailOf("analytics", pages, null)).toEqual(["Analytics"]);
	});

	it("knows which screens are made of pages, and lists them in order", () => {
		expect(isPaged("content")).toBe(true);
		expect(isPaged("leads")).toBe(false);
		expect(pagesOf("schedules").map((each) => each.label)).toEqual([
			"Queue",
			"Published",
			"Failed",
		]);
		expect(pagesOf("runs")).toEqual([]);
	});

	it("opens a page of a screen, and nothing that isn't one", () => {
		expect(opening(FIRST_PAGES, "content", "refs").content).toBe("refs");
		expect(opening(FIRST_PAGES, "content", "drafts").content).toBe("drafts");
		expect(opening(FIRST_PAGES, "content", "insights")).toEqual(FIRST_PAGES);
		expect(opening(FIRST_PAGES, "leads", "refs")).toEqual(FIRST_PAGES);
	});
});
