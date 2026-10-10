import { describe, expect, it } from "vitest";

import { isLinkedIn, nameFromTitle, profileUrl } from "@/linkedin";

describe("isLinkedIn", () => {
	it.each([
		["https://www.linkedin.com/in/jane/", true],
		["https://linkedin.com/feed/", true],
		["https://eg.linkedin.com/in/jane/", true],
		["https://notlinkedin.com/", false],
		["https://linkedin.com.evil.io/", false],
		["not a url", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isLinkedIn(url)).toBe(expected);
	});
});

describe("profileUrl", () => {
	it.each([
		["https://www.linkedin.com/in/jane-doe/", "https://www.linkedin.com/in/jane-doe"],
		[
			"https://www.linkedin.com/in/jane-doe/recent-activity/all/",
			"https://www.linkedin.com/in/jane-doe",
		],
		[
			"https://www.linkedin.com/in/jane-doe?miniProfileUrn=x",
			"https://www.linkedin.com/in/jane-doe",
		],
		["https://www.linkedin.com/in/", null],
		["https://www.linkedin.com/company/neuodev/", null],
		["https://www.linkedin.com/feed/", null],
		["https://example.com/in/jane-doe", null],
		[undefined, null],
	])("%s → %s", (url, expected) => {
		expect(profileUrl(url)).toBe(expected);
	});
});

describe("nameFromTitle", () => {
	it.each([
		["Jane Doe | LinkedIn", "Jane Doe"],
		["(3) Jane Doe | LinkedIn", "Jane Doe"],
		["(99+) Jane Doe | LinkedIn", "Jane Doe"],
		["LinkedIn", null],
		["", null],
		[undefined, null],
	])("%s → %s", (title, expected) => {
		expect(nameFromTitle(title)).toBe(expected);
	});
});
