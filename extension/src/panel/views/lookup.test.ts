import { type Lead, LeadIdSchema, safe, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { settled, shelved } from "@/panel/views/lookup";

/** Jane Doe, a lead on the list (not archived), added at 1791000000000. */
const lead: Lead = {
	id: LeadIdSchema.parse("1"),
	ownerId: UserIdSchema.parse("omar"),
	linkedinUrl: "https://www.linkedin.com/in/jane-doe",
	name: "Jane Doe",
	pictureUrl: null,
	headline: "Recruiter at Acme",
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
	archivedAt: null,
	tagIds: [],
	companyTagIds: [],
	stage: null,
};

describe("settled", () => {
	it("shows a lead the app found", () => {
		expect(settled(safe(() => lead))).toEqual({ state: "found", lead });
	});

	it("offers to add a profile the app does not know", () => {
		expect(settled(safe(() => null))).toEqual({ state: "missing" });
	});

	it("explains why the app could not answer", () => {
		const failed = safe<Lead | null>(() => {
			throw new Error("The Xsocial app closed the connection.");
		});
		expect(settled(failed)).toEqual({
			state: "failed",
			error: "The Xsocial app closed the connection.",
		});
	});
});

describe("shelved", () => {
	it("archives a lead on the list, at the moment given", () => {
		expect(shelved(lead, 1792000000000)).toEqual({ ...lead, archivedAt: 1792000000000 });
	});

	it("puts an archived lead back on the list", () => {
		expect(shelved({ ...lead, archivedAt: 1791500000000 }, 1792000000000)).toEqual(lead);
	});
});
