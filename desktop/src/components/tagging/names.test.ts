import { type SubjectTag, SubjectTagIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { tagNames } from "@/components/tagging/names";
import type { Loaded } from "@/hooks/command";

/** A tag of the org's, its id its name lower-cased: tag("Hiring") → hiring, "Hiring". */
const tag = (name: string): SubjectTag => ({
	id: SubjectTagIdSchema.parse(name.toLowerCase()),
	name,
	description: `What ${name} means.`,
	createdBy: UserIdSchema.parse("omar"),
	createdAt: 1,
	updatedAt: 1,
});

/** The org's tags in the order they were added, loaded. */
const TAGS: Loaded<SubjectTag[]> = {
	state: "ready",
	data: [tag("Customer"), tag("Hiring"), tag("Partner")],
};

/** Tag ids from their texts: ids("hiring") → [the SubjectTagId hiring]. */
const ids = (...texts: string[]) => texts.map((text) => SubjectTagIdSchema.parse(text));

describe("tagNames", () => {
	it("names the tags it has in the order the org added them", () => {
		expect(tagNames(ids("partner", "customer"), TAGS)).toEqual(["Customer", "Partner"]);
	});

	it("leaves out a tag removed meanwhile", () => {
		expect(tagNames(ids("hiring", "gone"), TAGS)).toEqual(["Hiring"]);
	});

	it("names none while the org's tags load", () => {
		expect(tagNames(ids("hiring"), { state: "loading" })).toEqual([]);
	});
});
