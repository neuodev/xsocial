import { LeadIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Lead } from "@/desktop";
import {
	addable,
	profilesKey,
	profilesOf,
	seen,
	shortfall,
	tally,
	toggled,
	without,
} from "@/panel/people";
import type { Person } from "@/search";

const person = (slug: string): Person => ({
	profile: `https://www.linkedin.com/in/${slug}`,
	name: slug,
	headline: null,
	location: null,
	picture: null,
});

const lead = (slug: string): Lead => ({
	id: LeadIdSchema.parse(slug),
	ownerId: UserIdSchema.parse("omar"),
	linkedinUrl: `https://www.linkedin.com/in/${slug}`,
	name: null,
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
	archivedAt: null,
	tagIds: [],
	companyTagIds: [],
	stage: null,
});

describe("profilesKey", () => {
	it("changes with the profiles the page shows, not with what else it shows of them", () => {
		const pictured = { ...person("jane"), picture: "https://media.licdn.com/jane.jpg" };

		expect(profilesKey([person("jane"), person("john")])).toBe(
			"https://www.linkedin.com/in/jane\nhttps://www.linkedin.com/in/john",
		);
		expect(profilesKey([pictured])).toBe(profilesKey([person("jane")]));
		expect(profilesKey([])).toBe("");
		expect(profilesKey(null)).toBeNull();
	});
});

describe("profilesOf", () => {
	it("reads back the profiles a key holds, in the page's order", () => {
		expect(profilesOf("https://www.linkedin.com/in/jane")).toEqual([
			"https://www.linkedin.com/in/jane",
		]);
		expect(
			profilesOf("https://www.linkedin.com/in/jane\nhttps://www.linkedin.com/in/john"),
		).toEqual(["https://www.linkedin.com/in/jane", "https://www.linkedin.com/in/john"]);
	});

	it("reads no profiles from a page showing no one, not one empty profile", () => {
		expect(profilesOf("")).toEqual([]);
	});
});

describe("seen", () => {
	it("sends what the search shows about each person picked", () => {
		const jane: Person = {
			profile: "https://www.linkedin.com/in/jane",
			name: "Jane Doe",
			headline: "Recruiter at Acme",
			location: "Cairo, Egypt",
			picture: "https://media.licdn.com/jane.jpg",
		};

		expect(seen([jane.profile], [jane, person("john")])).toEqual([
			{
				profile: jane.profile,
				name: "Jane Doe",
				headline: "Recruiter at Acme",
				location: "Cairo, Egypt",
				pictureUrl: "https://media.licdn.com/jane.jpg",
			},
		]);
	});

	it("sends the address alone for a profile no longer on the page, or a page not read", () => {
		const sam = "https://www.linkedin.com/in/sam";
		const alone = { profile: sam, name: null, headline: null, location: null, pictureUrl: null };

		expect(seen([sam], [person("jane")])).toEqual([alone]);
		expect(seen([sam], null)).toEqual([alone]);
	});
});

describe("addable", () => {
	it("leaves out the people who are leads already", () => {
		const leads = new Set(["https://www.linkedin.com/in/jane"]);
		expect(addable([person("jane"), person("john")], leads)).toEqual([person("john")]);
	});

	it("keeps everyone when nobody is a lead", () => {
		expect(addable([person("jane")], new Set())).toEqual([person("jane")]);
	});
});

describe("toggled", () => {
	it("picks a profile that was not picked", () => {
		expect(toggled(new Set(["jane"]), "john")).toEqual(new Set(["jane", "john"]));
	});

	it("drops a profile that was picked", () => {
		expect(toggled(new Set(["jane"]), "jane")).toEqual(new Set());
	});
});

describe("without", () => {
	it("drops the given profiles and ignores those not picked", () => {
		expect(without(new Set(["jane", "john"]), ["jane", "sam"])).toEqual(new Set(["john"]));
	});
});

describe("shortfall", () => {
	it("says nothing when every profile was added", () => {
		expect(
			shortfall({ leads: [lead("jane"), lead("john")], rejected: [], blocked: [] }),
		).toBeNull();
	});

	it("counts the profiles the app turned down", () => {
		expect(shortfall({ leads: [lead("jane")], rejected: ["x"], blocked: [] })).toBe(
			"1 profile could not be added.",
		);
		expect(shortfall({ leads: [], rejected: ["x", "y"], blocked: [] })).toBe(
			"2 profiles could not be added.",
		);
	});

	it("tells the blocked profiles apart", () => {
		expect(shortfall({ leads: [lead("jane")], rejected: [], blocked: ["y"] })).toBe(
			"1 is on your blocklist.",
		);
		expect(shortfall({ leads: [lead("jane")], rejected: ["x"], blocked: ["y", "z"] })).toBe(
			"1 profile could not be added. 2 are on your blocklist.",
		);
	});
});

describe("tally", () => {
	it.each([
		[10, 0, "10 people"],
		[10, 3, "10 people · 3 already leads"],
		[10, 1, "10 people · 1 already a lead"],
		[1, 1, "1 person · 1 already a lead"],
	])("%i people, %i leads → %s", (people, leads, expected) => {
		expect(tally(people, leads)).toBe(expected);
	});
});
