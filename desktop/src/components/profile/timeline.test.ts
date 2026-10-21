import { describe, expect, it } from "vitest";

import type { Response } from "@/api";
import { olderText, responseVerb } from "@/components/profile/timeline";

const fields = {
	id: "r1",
	engagementId: "e1",
	by: { name: "Jane Doe", url: null },
	byLead: true,
	madeAt: 1,
	createdAt: 1,
};

describe("responseVerb", () => {
	const cases: [Response, string][] = [
		[{ ...fields, part: "reaction", reaction: "like" }, "responded with a like"],
		[{ ...fields, part: "reaction", reaction: "celebrate" }, "responded with Celebrate"],
		[{ ...fields, part: "reaction", reaction: null }, "responded"],
		[
			{ ...fields, part: "reply", text: "Thanks!", urn: "urn:li:comment:(1,2)" },
			"responded with a reply",
		],
	];
	it.each(cases)("says %j as %j", (response, verb) => {
		expect(responseVerb(response)).toBe(verb);
	});
});

describe("olderText", () => {
	it("says how many older activities are left out", () => {
		expect(olderText(1)).toBe("Showing the latest 50; 1 older activity is not shown.");
		expect(olderText(1200)).toBe("Showing the latest 50; 1,200 older activities are not shown.");
	});
});
