import { describe, expect, it } from "vitest";

import { CompanySchema, companyName } from "@/app/companies";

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

describe("CompanySchema", () => {
	it("refuses a field the app doesn't send", () => {
		const company = {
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
		expect(CompanySchema.safeParse(company).success).toBe(true);
		expect(CompanySchema.safeParse({ ...company, extra: 1 }).success).toBe(false);
	});
});
