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
// header beside the link to her company, her name, title and location.
const OWN = `/people/${ID}?organizationId=5fc7b04b89468a00d6c6706e`;
const HEADER = {
	name: "Maryam Amer",
	title: "Technical Recruiter at World Of Systems & Software (شركة عالم النظم والبرامج)",
	location: "·Cairo, Egypt",
};
// A link outside any header, as `read` gathers it.
const bare = (href: string, owner: string | null) => ({
	href,
	owner,
	name: null,
	title: null,
	location: null,
});
const page: Page = {
	url: `https://app.apollo.io/#/people/${ID}?overrideScoreId=score`,
	title: "Maryam Amer - Apollo",
	links: [{ href: "http://www.linkedin.com/in/maryam-amer-0092ab202", owner: OWN, ...HEADER }],
};

describe("person", () => {
	it("reads the person's LinkedIn profile and what the header says about them", () => {
		expect(person(page)).toEqual({
			profile: "https://www.linkedin.com/in/maryam-amer-0092ab202",
			name: "Maryam Amer",
			headline: "Technical Recruiter at World Of Systems & Software (شركة عالم النظم والبرامج)",
			location: "Cairo, Egypt",
		});
	});

	it("falls back to the tab's title for a header without a name", () => {
		const links = page.links.map((link) => ({ ...link, name: null, title: "  ", location: null }));
		expect(person({ ...page, links })).toEqual({
			profile: "https://www.linkedin.com/in/maryam-amer-0092ab202",
			name: "Maryam Amer",
			headline: null,
			location: null,
		});
	});

	it("takes the link beside this person, not another's", () => {
		const links = [
			bare("https://www.linkedin.com/in/someone-else", "/people/5d60f275a3ae613fece47c74"),
			...page.links,
		];
		expect(person({ ...page, links })?.profile).toBe(
			"https://www.linkedin.com/in/maryam-amer-0092ab202",
		);
	});

	it("waits while the page still shows the person before", () => {
		const links = [
			{
				...HEADER,
				href: "https://www.linkedin.com/in/the-person-before",
				owner: "/people/5d60f275a3ae613fece47c74?organizationId=5fc7b04b89468a00d6c6706e",
			},
		];
		expect(person({ ...page, links })).toBeNull();
	});

	it("skips a link with no person around it", () => {
		const links = [bare("http://www.linkedin.com/in/maryam-amer-0092ab202", null)];
		expect(person({ ...page, links })).toBeNull();
	});

	it("finds nobody when Apollo has no LinkedIn profile for them", () => {
		const links = [{ ...HEADER, href: "https://www.linkedin.com/company/wos", owner: OWN }];
		expect(person({ ...page, links })).toBeNull();
	});

	it("finds nobody away from a person's page", () => {
		expect(person({ ...page, url: "https://app.apollo.io/#/people?page=2" })).toBeNull();
	});

	it("names them from the header when the title has no name, and not at all with neither", () => {
		expect(person({ ...page, title: "Apollo" })?.name).toBe("Maryam Amer");
		const links = page.links.map((link) => ({ ...link, name: null }));
		expect(person({ ...page, title: "Apollo", links })?.name).toBeNull();
	});
});
