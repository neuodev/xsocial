import { describe, expect, it } from "vitest";

import { findLeadTarget } from "@/visit";

describe("findLeadTarget", () => {
	it.each([
		[
			"https://www.linkedin.com/in/Jane-Doe/recent-activity/all/",
			{ site: "linkedin", profile: "https://www.linkedin.com/in/jane-doe" },
		],
		["https://app.apollo.io/#/people/6791d136b78ed20001521b8a", { site: "apollo" }],
		["https://www.linkedin.com/feed/", null],
		["https://www.linkedin.com/search/results/people/?keywords=recruiter", null],
		["https://app.apollo.io/#/people?page=2", null],
		["https://example.com/", null],
		[undefined, null],
	])("%s → %j", (url, expected) => {
		expect(findLeadTarget(url)).toEqual(expected);
	});
});
