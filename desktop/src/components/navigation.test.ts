import { describe, expect, it } from "vitest";

import {
	FIRST_PAGES,
	FIRST_VIEWS,
	isPaged,
	isRoot,
	isViewed,
	opening,
	pagesOf,
	trailOf,
	viewing,
	viewsOf,
} from "@/components/navigation";

describe("navigation", () => {
	it("names the path to the page open, a module's own page by the module alone", () => {
		const pages = { ...FIRST_PAGES, content: "refs" as const, leads: "activities" as const };
		expect(trailOf("content", pages, null)).toEqual(["Content", "Refs"]);
		expect(trailOf("leads", pages, null)).toEqual(["Leads", "Activities"]);
		expect(trailOf("settings", pages, null)).toEqual(["Settings", "Account"]);
		expect(trailOf("leads", FIRST_PAGES, null)).toEqual(["Leads"]);
		expect(trailOf("leads", FIRST_PAGES, "Jane Doe")).toEqual(["Leads", "Jane Doe"]);
		expect(trailOf("agent", pages, null)).toEqual(["Agent"]);
	});

	it("lists a module's pages under it, its own page apart", () => {
		expect(isPaged("leads")).toBe(true);
		expect(isPaged("agent")).toBe(false);
		expect(pagesOf("leads").map((each) => each.label)).toEqual([
			"Companies",
			"Activities",
			"Schedules",
			"Runs",
			"Analytics",
		]);
		expect(isRoot("leads", "leads")).toBe(true);
		expect(isRoot("leads", "runs")).toBe(false);
		expect(isRoot("content", "ideas")).toBe(false);
		expect(pagesOf("agent")).toEqual([]);
	});

	it("lists the views of a page made of them", () => {
		expect(isViewed("activities")).toBe(true);
		expect(isViewed("runs")).toBe(false);
		expect(viewsOf("schedules").map((each) => each.label)).toEqual([
			"Queue",
			"Published",
			"Failed",
		]);
		expect(viewsOf("runs")).toEqual([]);
	});

	it("opens a page of a screen, and nothing that isn't one", () => {
		expect(opening(FIRST_PAGES, "content", "refs").content).toBe("refs");
		expect(opening(FIRST_PAGES, "leads", "runs").leads).toBe("runs");
		expect(opening(FIRST_PAGES, "content", "runs")).toEqual(FIRST_PAGES);
		expect(opening(FIRST_PAGES, "agent", "refs")).toEqual(FIRST_PAGES);
	});

	it("opens a view of a page, and nothing that isn't one", () => {
		expect(viewing(FIRST_VIEWS, "activities", "feed").activities).toBe("feed");
		expect(viewing(FIRST_VIEWS, "schedules", "feed")).toEqual(FIRST_VIEWS);
		expect(viewing(FIRST_VIEWS, "runs", "feed")).toEqual(FIRST_VIEWS);
	});
});
