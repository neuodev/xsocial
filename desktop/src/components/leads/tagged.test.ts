import { LeadIdSchema, type SubjectTag, SubjectTagIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Lead, TagFilter } from "@/api";
import {
	matchedCompanyTags,
	type NamedFilter,
	NO_TAGS,
	tagFilterOf,
	tagsDetail,
} from "@/components/leads/tagged";

/** A tag's id from a fixture's text: "hiring" → the SubjectTagId "hiring". */
const tagId = (text: string) => SubjectTagIdSchema.parse(text);

/** A tag named `name`, its id the name lower-cased: "Hiring" → id "hiring". */
const tag = (name: string): SubjectTag => ({
	id: tagId(name.toLowerCase()),
	name,
	description: `What ${name} means.`,
	createdBy: UserIdSchema.parse("omar"),
	createdAt: 1,
	updatedAt: 1,
});

/** A set's tags by id: Champion, Buyer, Hiring and Fintech. */
const tagById = new Map(
	["Champion", "Buyer", "Hiring", "Fintech"]
		.map(tag)
		.map((subjectTag) => [subjectTag.id, subjectTag]),
);

const filter = (mode: TagFilter["mode"], ...ids: string[]): TagFilter => ({
	ids: ids.map(tagId),
	mode,
});

const named = (tagFilter: TagFilter | null): NamedFilter => ({ filter: tagFilter, tagById });

const jane: Lead = {
	id: LeadIdSchema.parse("jane"),
	ownerId: UserIdSchema.parse("omar"),
	linkedinUrl: "https://www.linkedin.com/in/jane-doe",
	name: "Jane Doe",
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1,
	removedAt: null,
	archivedAt: null,
	tagIds: [],
	companyTagIds: [tagId("hiring"), tagId("fintech")],
};

describe("tagFilterOf", () => {
	it("filters nothing while nothing is picked", () => {
		expect(tagFilterOf(NO_TAGS)).toBeNull();
	});

	it("sends the picks with their mode", () => {
		expect(tagFilterOf({ values: [tagId("buyer")], mode: "exclude" })).toEqual(
			filter("exclude", "buyer"),
		);
	});
});

describe("matchedCompanyTags", () => {
	it("shows the tags of its companies a filter includes", () => {
		expect(matchedCompanyTags(jane, filter("any", "hiring", "buyer"))).toEqual(["hiring"]);
		expect(matchedCompanyTags(jane, filter("all", "hiring", "fintech"))).toEqual([
			"hiring",
			"fintech",
		]);
	});

	it("shows none without a filter, or for one excluding them", () => {
		expect(matchedCompanyTags(jane, null)).toEqual([]);
		expect(matchedCompanyTags(jane, filter("exclude", "hiring"))).toEqual([]);
	});
});

describe("tagsDetail", () => {
	it("says nothing without a tag filter", () => {
		expect(tagsDetail(named(null), named(null))).toBe("");
	});

	it("names the lead tags held any, all or none of", () => {
		expect(tagsDetail(named(filter("any", "champion")), named(null))).toBe("Tagged “Champion”.");
		expect(tagsDetail(named(filter("any", "champion", "buyer")), named(null))).toBe(
			"Tagged “Champion” or “Buyer”.",
		);
		expect(tagsDetail(named(filter("all", "champion", "buyer", "hiring")), named(null))).toBe(
			"Tagged “Champion”, “Buyer” and “Hiring”.",
		);
		expect(tagsDetail(named(filter("exclude", "buyer")), named(null))).toBe("Not tagged “Buyer”.");
	});

	it("names the company tags after the lead's", () => {
		expect(tagsDetail(named(filter("any", "champion")), named(filter("any", "hiring")))).toBe(
			"Tagged “Champion”, at a company tagged “Hiring”.",
		);
		expect(tagsDetail(named(null), named(filter("exclude", "hiring", "fintech")))).toBe(
			"At no company tagged “Hiring” or “Fintech”.",
		);
	});

	it("leaves out a tag removed meanwhile", () => {
		expect(tagsDetail(named(filter("any", "champion", "gone")), named(null))).toBe(
			"Tagged “Champion”.",
		);
	});
});
