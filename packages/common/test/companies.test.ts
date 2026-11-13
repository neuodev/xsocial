import { describe, expect, it } from "vitest";

import { type Company, CompanySchema, companiesOffered, companyName } from "@/app/companies";

const NEUODEV = "https://www.linkedin.com/company/neuodev";

describe("companyName", () => {
	it("names a company by its name once known", () => {
		expect(companyName({ name: "Neuodev", linkedinUrl: NEUODEV })).toBe("Neuodev");
	});

	it("names one still being looked up by its page's slug", () => {
		expect(companyName({ name: null, linkedinUrl: NEUODEV })).toBe("neuodev");
		expect(
			companyName({ name: null, linkedinUrl: "https://www.linkedin.com/company/%D8%A3" }),
		).toBe("أ");
	});
});

describe("companiesOffered", () => {
	it("offers the lead's own first, then the latest followed, each once", () => {
		const named = (id: string): Company => ({ ...company(), id });
		const offered = companiesOffered([named("n")], [named("a"), named("n"), named("g")]);
		expect(offered.map((each) => each.id)).toEqual(["n", "a", "g"]);
	});
});

// A company still being looked up, its id "c".
function company(): Company {
	return {
		id: "c",
		linkedinUrl: NEUODEV,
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
		createdBy: "jane",
		lookedUpAt: null,
		leadCount: 0,
		tagIds: [],
		createdAt: 1,
		updatedAt: 1,
	};
}

describe("CompanySchema", () => {
	it("refuses a field the app doesn't send", () => {
		expect(CompanySchema.safeParse(company()).success).toBe(true);
		expect(CompanySchema.safeParse({ ...company(), extra: 1 }).success).toBe(false);
	});
});
