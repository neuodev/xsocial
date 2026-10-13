import { describe, expect, it } from "vitest";

import { blockedLine, handle } from "@/panel/blocklist";

const blocked = (slug: string) => ({
	id: slug,
	linkedinUrl: `https://www.linkedin.com/in/${slug}`,
	createdAt: 0,
});

describe("blockedLine", () => {
	it("says how many were blocked", () => {
		expect(blockedLine({ blocked: [blocked("jane")], rejected: [], removedLeads: 0 })).toBe(
			"Blocked 1 profile.",
		);
	});

	it("says how many leads it took off, and what was not a profile", () => {
		expect(
			blockedLine({
				blocked: [blocked("jane"), blocked("john")],
				rejected: ["acme.com"],
				removedLeads: 1,
			}),
		).toBe("Blocked 2 profiles, and took 1 off your leads. Not a LinkedIn profile: acme.com");
	});
});

describe("handle", () => {
	it("shows a profile by its handle, decoded", () => {
		expect(handle("https://www.linkedin.com/in/jane-doe")).toBe("jane-doe");
		expect(handle("https://www.linkedin.com/in/%D8%B3%D8%A7%D8%B1%D8%A9")).toBe("سارة");
	});

	it("keeps what does not decode, and a link without a handle", () => {
		expect(handle("https://www.linkedin.com/in/%zz")).toBe("%zz");
		expect(handle("https://www.linkedin.com/")).toBe("https://www.linkedin.com/");
	});
});
