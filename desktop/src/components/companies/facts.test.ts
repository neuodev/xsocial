import { type Company, CompanyIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	ANYONE,
	aboutOf,
	factsOf,
	filterOf,
	linkOf,
	MINE,
	NO_ONE,
	noneText,
	siteOf,
} from "@/components/companies/facts";

/** A company still being looked up, followed by jane, with what `known` says of it. */
const company = (known: Partial<Company>): Company => ({
	id: CompanyIdSchema.parse("c"),
	linkedinUrl: "https://www.linkedin.com/company/neuodev",
	linkedinId: null,
	name: null,
	tagline: null,
	description: null,
	website: null,
	logoUrl: null,
	industries: [],
	specialities: [],
	employeeCount: null,
	employeeRange: null,
	followerCount: null,
	foundedYear: null,
	headquarters: null,
	companyType: null,
	phone: null,
	assigneeId: null,
	createdBy: UserIdSchema.parse("jane"),
	lookedUpAt: null,
	leadCount: 0,
	tagIds: [],
	createdAt: 1,
	updatedAt: 1,
	...known,
});

describe("factsOf", () => {
	it("lists what is known, in order", () => {
		const facts = factsOf(
			company({
				industries: ["Software", "Cloud"],
				employeeRange: "51-200",
				employeeCount: 1240,
				foundedYear: 2019,
				headquarters: "Cairo, Egypt",
			}),
		);
		expect(facts).toEqual([
			{ name: "Industry", value: "Software, Cloud" },
			{ name: "Size", value: "51-200 · 1,240 on LinkedIn" },
			{ name: "Founded", value: "2019" },
			{ name: "Headquarters", value: "Cairo, Egypt" },
		]);
	});

	it("lists nothing for a company still being looked up", () => {
		expect(factsOf(company({}))).toEqual([]);
	});
});

describe("aboutOf", () => {
	it("says its tagline, else its industries, else nothing", () => {
		expect(aboutOf(company({ tagline: "Hire well", industries: ["HR"] }))).toBe("Hire well");
		expect(aboutOf(company({ industries: ["HR", "Software"] }))).toBe("HR, Software");
		expect(aboutOf(company({}))).toBeNull();
	});
});

describe("websites", () => {
	it("shows a website bare and opens it over https", () => {
		expect(siteOf("https://www.neuodev.com/")).toBe("neuodev.com");
		expect(linkOf("neuodev.com")).toBe("https://neuodev.com");
		expect(linkOf("http://neuodev.com")).toBe("http://neuodev.com");
	});
});

describe("filterOf", () => {
	it("asks only for what narrows the list", () => {
		expect(filterOf("", ANYONE)).toEqual({});
		expect(filterOf("acme", MINE)).toEqual({ search: "acme", assignee: "me" });
		expect(filterOf("", "u1")).toEqual({ assignee: "u1" });
	});
});

describe("noneText", () => {
	it("says why the list is empty, or leaves it to the empty state", () => {
		expect(noneText("", ANYONE)).toBeNull();
		expect(noneText("acme", ANYONE)).toBe("No companies match “acme”.");
		expect(noneText("", MINE)).toBe("No companies assigned to you.");
		expect(noneText("", NO_ONE)).toBe("No unassigned companies.");
		expect(noneText("", "u1")).toBe("No companies assigned to them.");
	});
});
