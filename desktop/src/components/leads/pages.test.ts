import { describe, expect, it } from "vitest";

import type { Lead, LeadPage } from "@/api";
import { loadedLeads, nextOffset, without } from "@/components/leads/pages";

const lead = (id: string): Lead => ({
	id,
	linkedinUrl: `https://www.linkedin.com/in/${id}`,
	name: null,
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
});

// A page of the leads with these ids, out of `total` matching.
const page = (ids: string, total: number): LeadPage => ({
	leads: ids.split(" ").map(lead),
	total,
	next: null,
});

const ids = (leads: readonly Lead[]) => leads.map((each) => each.id).join(" ");

describe("loadedLeads", () => {
	it("joins the pages in order", () => {
		expect(ids(loadedLeads([page("a b", 4), page("c d", 4)]))).toBe("a b c d");
	});

	it("shows a lead pulled into the reloaded first page once, where it first appears", () => {
		expect(ids(loadedLeads([page("a b c", 5), page("c d e", 5)]))).toBe("a b c d e");
	});

	it("has none without pages", () => {
		expect(loadedLeads([])).toEqual([]);
	});
});

describe("nextOffset", () => {
	it("starts the next page where the leads loaded end", () => {
		expect(nextOffset([page("a b c", 120)])).toBe(3);
	});

	it("counts a lead in two pages once", () => {
		expect(nextOffset([page("a b c", 120), page("c d e", 120)])).toBe(5);
	});

	it("has no next page once every lead is loaded", () => {
		expect(nextOffset([page("a b c", 3)])).toBeNull();
	});

	it("has no next page before the first", () => {
		expect(nextOffset([])).toBeNull();
	});
});

describe("without", () => {
	it("takes the removed leads out of every page", () => {
		const pages = without([page("a b", 4), page("c d", 4)], ["b", "c"]);

		expect(pages.map((each) => ids(each.leads))).toEqual(["a", "d"]);
	});
});
