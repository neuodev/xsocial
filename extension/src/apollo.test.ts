import { describe, expect, it } from "vitest";

import { isApollo, nameFromTitle, type Page, person, personId } from "@/apollo";

const ID = "6791d136b78ed20001521b8a";

describe("isApollo", () => {
	it.each([
		[`https://app.apollo.io/#/people/${ID}`, true],
		["https://app.apollo.io/", true],
		["https://www.apollo.io/pricing", false],
		["https://app.apollo.io.evil.io/", false],
		["not a url", false],
		[undefined, false],
	])("%s → %s", (url, expected) => {
		expect(isApollo(url)).toBe(expected);
	});
});

describe("personId", () => {
	it.each([
		[`https://app.apollo.io/#/people/${ID}?overrideScoreId=score`, ID],
		[`https://app.apollo.io/#/people/${ID}`, ID],
		[`https://app.apollo.io/#/people/${ID}/`, ID],
		["https://app.apollo.io/#/people?page=2", null],
		["https://app.apollo.io/#/companies/5fc7b04b89468a00d6c6706e", null],
		["https://app.apollo.io/", null],
		["https://www.linkedin.com/in/jane/", null],
		[undefined, null],
	])("%s → %s", (url, expected) => {
		expect(personId(url)).toBe(expected);
	});
});

describe("nameFromTitle", () => {
	it.each([
		["Maryam Amer - Apollo", "Maryam Amer"],
		["Apollo", null],
		["", null],
	])("%s → %s", (title, expected) => {
		expect(nameFromTitle(title)).toBe(expected);
	});
});

// The page as Apollo draws Maryam Amer's (read from a saved copy): one LinkedIn link, in the
// header beside the link to her company.
const OWN = `/people/${ID}?organizationId=5fc7b04b89468a00d6c6706e`;
const page: Page = {
	url: `https://app.apollo.io/#/people/${ID}?overrideScoreId=score`,
	title: "Maryam Amer - Apollo",
	links: [{ href: "http://www.linkedin.com/in/maryam-amer-0092ab202", owner: OWN }],
};

describe("person", () => {
	it("reads the person's LinkedIn profile and name", () => {
		expect(person(page)).toEqual({
			profile: "https://www.linkedin.com/in/maryam-amer-0092ab202",
			name: "Maryam Amer",
		});
	});

	it("takes the link beside this person, not another's", () => {
		const links = [
			{
				href: "https://www.linkedin.com/in/someone-else",
				owner: "/people/5d60f275a3ae613fece47c74",
			},
			...page.links,
		];
		expect(person({ ...page, links })?.profile).toBe(
			"https://www.linkedin.com/in/maryam-amer-0092ab202",
		);
	});

	it("waits while the page still shows the person before", () => {
		const links = [
			{
				href: "https://www.linkedin.com/in/the-person-before",
				owner: "/people/5d60f275a3ae613fece47c74?organizationId=5fc7b04b89468a00d6c6706e",
			},
		];
		expect(person({ ...page, links })).toBeNull();
	});

	it("skips a link with no person around it", () => {
		const links = [{ href: "http://www.linkedin.com/in/maryam-amer-0092ab202", owner: null }];
		expect(person({ ...page, links })).toBeNull();
	});

	it("finds nobody when Apollo has no LinkedIn profile for them", () => {
		const links = [{ href: "https://www.linkedin.com/company/wos", owner: OWN }];
		expect(person({ ...page, links })).toBeNull();
	});

	it("finds nobody away from a person's page", () => {
		expect(person({ ...page, url: "https://app.apollo.io/#/people?page=2" })).toBeNull();
	});

	it("keeps the profile when the title has no name", () => {
		expect(person({ ...page, title: "Apollo" })?.name).toBeNull();
	});
});
