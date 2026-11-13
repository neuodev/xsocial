import type { Company } from "@xsocial/common";

import type { CompanyFilter } from "@/api";
import { bareUrl, compact, count } from "@/format";

/**
 * The rules behind the Companies screens, kept apart from React so they are tested on their own
 * (facts.test.ts): what a company's page lists of it, what its row says under its name, and what
 * the assignee filter asks for.
 */

/** One fact of a company, as its page's Details card lists it: a name and its value. */
export type Fact = { name: string; value: string };

/**
 * What HarvestAPI told of a company, as its page's Details card lists it, in that order, each left
 * out while unknown.
 *
 * | company                                                        | facts                                   |
 * | -------------------------------------------------------------- | --------------------------------------- |
 * | industries ["Software", "Cloud"]                               | Industry: Software, Cloud               |
 * | employeeRange "51-200", employeeCount 64                       | Size: 51-200 · 64 on LinkedIn           |
 * | employeeRange null, employeeCount 64                           | Size: 64 on LinkedIn                    |
 * | foundedYear 2019, headquarters "Cairo, Egypt"                  | Founded: 2019, Headquarters: Cairo, …   |
 * | followerCount 25000000                                         | Followers: 25M                          |
 * | nothing known (still being looked up)                          | none                                    |
 */
export function factsOf(company: Company): Fact[] {
	const facts: (Fact | null)[] = [
		known("Industry", joined(company.industries)),
		known("Size", sizeOf(company)),
		known("Type", company.companyType),
		known("Founded", yearOf(company.foundedYear)),
		known("Headquarters", company.headquarters),
		known("Followers", compactOf(company.followerCount)),
		known("Specialities", joined(company.specialities)),
		known("Phone", company.phone),
	];
	return facts.filter((fact) => fact !== null);
}

/**
 * What a company's row says in grey after its name: its tagline, else its industries; none while
 * neither is known.
 *
 *   tagline "Every person, every org" → "Every person, every org"
 *   no tagline, industries ["Software"] → "Software"
 *   neither → null
 */
export function aboutOf(company: Company): string | null {
	if (company.tagline !== null) return company.tagline;
	return joined(company.industries);
}

/**
 * A website as a row or a field shows it, its scheme and "www." dropped:
 * "https://www.neuodev.com/" → "neuodev.com".
 */
export function siteOf(website: string): string {
	return bareUrl(website);
}

/**
 * A link the browser opens: the website as given when it has a scheme, else over https, as
 * LinkedIn often gives a bare host ("neuodev.com" → "https://neuodev.com").
 */
export function linkOf(website: string): string {
	if (/^https?:\/\//i.test(website)) return website;
	return `https://${website}`;
}

/** The assignee filter's value for every company. */
export const ANYONE = "anyone";
/** The assignee filter's value for the user's own. */
export const MINE = "me";
/** The assignee filter's value for those assigned to no one. */
export const NO_ONE = "none";

/**
 * What the list asks of the native side for a search and an assignee filter's value: every
 * company when the value is "anyone", else those of "me", of "none" or of that member.
 *
 * | search  | assignee | filter                                |
 * | ------- | -------- | ------------------------------------- |
 * | ""      | anyone   | {}                                    |
 * | "acme"  | me       | { search: "acme", assignee: "me" }    |
 * | ""      | <id>     | { assignee: "<id>" }                  |
 */
export function filterOf(search: string, assignee: string): CompanyFilter {
	const filter: CompanyFilter = {};
	if (search !== "") filter.search = search;
	if (assignee !== ANYONE) filter.assignee = assignee;
	return filter;
}

/**
 * What an empty list says.
 *
 * | search  | assignee | text                               |
 * | ------- | -------- | ---------------------------------- |
 * | ""      | anyone   | null (the empty state shows)       |
 * | "acme"  | anyone   | "No companies match “acme”."       |
 * | ""      | me       | "No companies assigned to you."    |
 * | ""      | none     | "No unassigned companies."         |
 * | ""      | <id>     | "No companies assigned to them."   |
 */
export function noneText(search: string, assignee: string): string | null {
	if (search === "" && assignee === ANYONE) return null;
	if (search !== "") return `No companies match “${search}”.`;
	if (assignee === MINE) return "No companies assigned to you.";
	if (assignee === NO_ONE) return "No unassigned companies.";
	return "No companies assigned to them.";
}

/**
 * Its size: the range it declares and how many LinkedIn counts there, those known.
 *
 *   "51-200", 64 → "51-200 · 64 on LinkedIn"; "51-200", null → "51-200"; null, 64 → "64 on
 *   LinkedIn"; null, null → null
 */
function sizeOf(company: Company): string | null {
	const counted =
		company.employeeCount === null ? null : `${count(company.employeeCount)} on LinkedIn`;
	const parts = [company.employeeRange, counted].filter((part) => part !== null);
	if (parts.length === 0) return null;
	return parts.join(" · ");
}

/** A fact, or none for an unknown value. */
function known(name: string, value: string | null): Fact | null {
	if (value === null) return null;
	return { name, value };
}

/** Texts as one line, none for none: ["Software", "Cloud"] → "Software, Cloud"; [] → null. */
function joined(values: string[]): string | null {
	if (values.length === 0) return null;
	return values.join(", ");
}

/** A year as written, none for none: 2019 → "2019". */
function yearOf(year: number | null): string | null {
	if (year === null) return null;
	return String(year);
}

/** A count short: 25000000 → "25M"; none for none. */
function compactOf(value: number | null): string | null {
	if (value === null) return null;
	return compact(value);
}
