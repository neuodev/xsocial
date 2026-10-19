import { safeAsync } from "@xsocial/common";

import { leadUrl } from "@/linkedin";

// What the extension reads from an Apollo person page (app.apollo.io), so the person Apollo shows
// can be added as a lead by their LinkedIn profile. Apollo is a single-page app whose routes live
// in the address's hash:
//
//   https://app.apollo.io/#/people/6791d136b78ed20001521b8a?overrideScoreId=score
//
// The page's header links to the person's LinkedIn profile, beside their name, and to their
// company, through an in-app link that carries the person's id in its `data-to` route:
//
//   <header-ish div>                                 ← the closest block holding both
//     <span>Maryam Amer</span>
//     <a href="http://www.linkedin.com/in/maryam-amer-0092ab202">
//     Technical Recruiter at <a data-to="/people/6791…?organizationId=5fc7…">World Of Systems</a>
//   </…>
//   …
//   <a data-to="/people/5d60…">                     ← similar people further down, other ids
//
// Apollo names its CSS classes with generated hashes ("zp_Rqu4V"), so nothing here relies on a
// class, only on those links and how they sit together.

// Apollo's web app, the site the manifest grants.
//
//   isApollo("https://app.apollo.io/#/people/6791…") → true
//   isApollo("https://www.apollo.io/pricing")        → false (the marketing site)
//   isApollo(undefined)                              → false
export function isApollo(url: string | undefined): boolean {
	if (url === undefined || !URL.canParse(url)) return false;
	return new URL(url).hostname === "app.apollo.io";
}

// The id of the person an Apollo page shows, from its hash route; null on any other page.
//
//   personId("https://app.apollo.io/#/people/6791d136b78ed20001521b8a?overrideScoreId=score")
//     → "6791d136b78ed20001521b8a"
//   personId("https://app.apollo.io/#/people?page=2")   → null (the people search)
//   personId("https://app.apollo.io/#/companies/5fc7…") → null (a company)
//   personId("https://www.linkedin.com/in/jane/")       → null (not Apollo)
export function personId(url: string | undefined): string | null {
	if (url === undefined || !isApollo(url)) return null;
	const route = new URL(url).hash.replace(/^#/, "");
	if (!URL.canParse(route, "https://app.apollo.io")) return null;
	const { pathname } = new URL(route, "https://app.apollo.io");
	return /^\/people\/([0-9a-f]+)\/?$/i.exec(pathname)?.at(1) ?? null;
}

// A link to LinkedIn on the page, beside the person it belongs to: the first `/people/…` route
// in the closest block around the link that has one (the header's, for the person's own link),
// and that block's name, title and location, each from the part Apollo marks with
// `data-interaction-boundary="Contact Header - <Name|Title|Location> Inline Edit"`, its text
// with runs of spaces made one. Null where the block has none, or there is no block.
//
//   { href: "http://www.linkedin.com/in/maryam-amer-0092ab202",
//     owner: "/people/6791…?organizationId=5fc7…",
//     name: "Maryam Amer", title: "Technical Recruiter at World Of Systems", location: "·Cairo, Egypt" }
export type Link = {
	href: string;
	owner: string | null;
	name: string | null;
	title: string | null;
	location: string | null;
};

// The raw strings `read` takes from the page, for `person` to make sense of.
export type Page = { url: string; title: string; links: Link[] };

export type ApolloPerson = {
	// In the app's form (`leadUrl`), so it matches a lead's `linkedinUrl` as it is.
	profile: string;
	// From the header, else the tab's title; null when neither has one.
	name: string | null;
	// What they do, as the header says: "Technical Recruiter at World Of Systems".
	headline: string | null;
	// Where they are: "Cairo, Egypt".
	location: string | null;
};

// The person on the page, by the LinkedIn profile their header links to. Null when the page is
// not a person's, when Apollo has no LinkedIn profile for them, or when it has not drawn them yet.
//
// Apollo changes the address before it redraws the page, so for a moment the address names the
// new person while the page still shows the one before, who may even list the new person among
// similar people. So a link only counts when the person route beside it is this person's.
//
//   url "…/#/people/6791…", title "Maryam Amer - Apollo",
//   links [{ href: "http://www.linkedin.com/in/maryam-amer-0092ab202",
//            owner: "/people/6791…?organizationId=5fc7…",
//            name: "Maryam Amer", title: "Technical Recruiter at WOS", location: "·Cairo, Egypt" }]
//     → { profile: "https://www.linkedin.com/in/maryam-amer-0092ab202", name: "Maryam Amer",
//         headline: "Technical Recruiter at WOS", location: "Cairo, Egypt" }
//   the same, but owner "/people/5d60…" (the page still shows the person before) → null
//   no link to a LinkedIn profile                                                 → null
export function person(page: Page): ApolloPerson | null {
	const id = personId(page.url);
	if (!id) return null;
	const found = page.links
		.filter((link) => link.owner !== null && routePerson(link.owner) === id)
		.flatMap((link) => {
			const profile = profileLink(link.href);
			if (!profile) return [];
			return [{ link, profile }];
		})
		.at(0);
	if (!found) return null;
	const { link, profile } = found;
	return {
		profile,
		name: cleaned(link.name) ?? nameFromTitle(page.title),
		headline: cleaned(link.title),
		location: cleaned(link.location?.replace(/^\s*·\s*/, "") ?? null),
	};
}

// A header part's text, trimmed; null when there is none or it is blank.
//
//   cleaned("  Cairo, Egypt ") → "Cairo, Egypt"
//   cleaned("  ")              → null
function cleaned(text: string | null): string | null {
	const trimmed = text?.trim();
	if (!trimmed) return null;
	return trimmed;
}

// The person id an in-app route leads to; null for a route anywhere else.
//
//   routePerson("/people/6791…?organizationId=5fc7…") → "6791…"
//   routePerson("/companies/5fc7…")                    → null
function routePerson(route: string): string | null {
	return personId(`https://app.apollo.io/#${route}`);
}

// The LinkedIn profile a link opens, in the app's form; null for a link anywhere else, including
// deeper into a profile. Apollo writes them with http.
//
//   "http://www.linkedin.com/in/maryam-amer-0092ab202" → "https://www.linkedin.com/in/maryam-amer-0092ab202"
//   "https://www.linkedin.com/company/neuodev"         → null
function profileLink(href: string): string | null {
	if (!URL.canParse(href)) return null;
	if (!/^\/in\/[^/]+\/?$/.test(new URL(href).pathname)) return null;
	return leadUrl(href);
}

// The person's name from the tab's title, which Apollo sets to "<name> - Apollo"; null when the
// title has no name.
//
//   nameFromTitle("Maryam Amer - Apollo") → "Maryam Amer"
//   nameFromTitle("Apollo")               → null
export function nameFromTitle(title: string): string | null {
	const name = title.replace(/\s*-\s*Apollo$/, "").trim();
	if (name === "" || name === "Apollo") return null;
	return name;
}

// Reads the page in tab `tabId` as it is now, as snapshot.ts does: a function run in the
// extension's isolated world, which only reads the DOM. It cannot reach this module's helpers,
// so it gathers the raw strings for `person`: each link to LinkedIn, the person route of the
// closest block around it that has one, and that block's name, title and location. Null when the
// tab cannot be read or has closed; its callers only read Apollo person pages.
export async function read(tabId: number): Promise<Page | null> {
	const injected = await safeAsync(() =>
		chrome.scripting.executeScript({
			target: { tabId },
			func: () => {
				const ROUTE = '[data-to^="/people/"]';
				const blockOf = (link: Element) => {
					let block = link.parentElement;
					while (block && !block.querySelector(ROUTE)) block = block.parentElement;
					return block;
				};
				const part = (block: Element | null, name: string) => {
					const boundary = `[data-interaction-boundary="Contact Header - ${name} Inline Edit"]`;
					const text = block?.querySelector(boundary)?.textContent;
					if (text === undefined || text === null) return null;
					return text.replace(/\s+/g, " ");
				};
				const links = [...document.querySelectorAll('a[href*="linkedin.com/in/"]')].flatMap(
					(link) => {
						const href = link.getAttribute("href");
						if (href === null) return [];
						const block = blockOf(link);
						const owner = block?.querySelector(ROUTE)?.getAttribute("data-to");
						return [
							{
								href,
								owner: owner ?? null,
								name: part(block, "Name"),
								title: part(block, "Title"),
								location: part(block, "Location"),
							},
						];
					},
				);
				return { url: window.location.href, title: document.title, links };
			},
		}),
	);
	if (injected.errored()) return null;
	const page = injected.unwrap().at(0)?.result;
	if (!page) return null;
	return page;
}
