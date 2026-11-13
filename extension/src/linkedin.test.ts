import { describe, expect, it } from "vitest";

import {
	companyUrl,
	isLinkedIn,
	isNotifications,
	isPeopleSearch,
	isPostPage,
	isProfileViews,
	leadUrl,
	nameFromTitle,
	profileUrl,
} from "@/linkedin";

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

describe("companyUrl", () => {
	it.each([
		["https://www.linkedin.com/company/neuodev/", "https://www.linkedin.com/company/neuodev"],
		[
			"https://www.linkedin.com/company/neuodev/people/?facetGeoRegion=x",
			"https://www.linkedin.com/company/neuodev",
		],
		["https://eg.linkedin.com/company/1035/posts/", "https://eg.linkedin.com/company/1035"],
		["https://www.linkedin.com/company/", null],
		["https://www.linkedin.com/in/jane-doe/", null],
		["https://example.com/company/neuodev", null],
		[undefined, null],
	])("%s → %s", (url, expected) => {
		expect(companyUrl(url)).toBe(expected);
	});
});

describe("isPeopleSearch", () => {
	it.each([
		["https://www.linkedin.com/search/results/people/?keywords=tech%20recruiter", true],
		["https://www.linkedin.com/search/results/people?keywords=x&page=2", true],
		["https://www.linkedin.com/search/results/all/?keywords=x", false],
		["https://www.linkedin.com/in/jane-doe/", false],
		["https://example.com/search/results/people/", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isPeopleSearch(url)).toBe(expected);
	});
});

describe("isProfileViews", () => {
	it.each([
		["https://www.linkedin.com/analytics/profile-views/", true],
		["https://www.linkedin.com/analytics/profile-views/?timeRange=x", true],
		["https://www.linkedin.com/me/profile-views/", true],
		["https://www.linkedin.com/analytics/recruiter-views/", false],
		["https://example.com/analytics/profile-views/", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isProfileViews(url)).toBe(expected);
	});
});

describe("isPostPage", () => {
	it.each([
		["https://www.linkedin.com/feed/update/urn:li:activity:7517479559219392512/", true],
		["https://www.linkedin.com/posts/mina-fahmi98_hr-share-7517479558535774208-H3BT/", true],
		[
			"https://www.linkedin.com/feed/?highlightedUpdateUrn=urn%3Ali%3Aactivity%3A7516610840712609792&highlightedUpdateType=REACTED_TO_YOUR_COMMENT",
			true,
		],
		["https://www.linkedin.com/feed/", false],
		["https://www.linkedin.com/posts/", false],
		["https://www.linkedin.com/in/jane-doe/", false],
		["https://example.com/feed/update/urn:li:activity:1/", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isPostPage(url)).toBe(expected);
	});
});

describe("isNotifications", () => {
	it.each([
		["https://www.linkedin.com/notifications/?filter=all", true],
		["https://www.linkedin.com/notifications", true],
		["https://www.linkedin.com/notifications-settings/", false],
		["https://www.linkedin.com/feed/", false],
		["https://example.com/notifications/", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isNotifications(url)).toBe(expected);
	});
});

describe("leadUrl", () => {
	it.each([
		["https://www.linkedin.com/in/jane-doe/", "https://www.linkedin.com/in/jane-doe"],
		["https://eg.linkedin.com/in/Jane-Doe/", "https://www.linkedin.com/in/jane-doe"],
		["https://www.linkedin.com/in/john.smith_99", "https://www.linkedin.com/in/john.smith_99"],
		[
			"https://www.linkedin.com/in/%d8%b3%d8%a7%d8%b1%d8%a9",
			"https://www.linkedin.com/in/%D8%B3%D8%A7%D8%B1%D8%A9",
		],
		["https://www.linkedin.com/in/o'brien", "https://www.linkedin.com/in/o%27brien"],
		["https://www.linkedin.com/in/%zz", null],
		["https://www.linkedin.com/company/neuodev/", null],
	])("%s → %s", (url, expected) => {
		expect(leadUrl(url)).toBe(expected);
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
