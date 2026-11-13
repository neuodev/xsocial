import { safe } from "@xsocial/common";

// What the extension reads from a tab's URL and title, without touching the page.

// linkedin.com and its subdomains, the sites the manifest grants. Chrome gives the extension
// no URL for tabs on other sites, which are not LinkedIn either.
//
//   isLinkedIn("https://www.linkedin.com/in/jane/") → true
//   isLinkedIn("https://linkedin.com/feed/")        → true
//   isLinkedIn("https://notlinkedin.com/")          → false
//   isLinkedIn(undefined)                           → false
export function isLinkedIn(url: string | undefined): boolean {
	if (url === undefined || !URL.canParse(url)) return false;
	return /(^|\.)linkedin\.com$/.test(new URL(url).hostname);
}

// The address of the person's profile the tab is on, including its subpages (their activity,
// their experience), with anything after the slug dropped; null on any other page. The app
// matches it to a lead whatever its form (canonical_url in src-tauri/src/models/leads.rs).
//
//   profileUrl("https://www.linkedin.com/in/jane-doe/")                    → "https://www.linkedin.com/in/jane-doe"
//   profileUrl("https://www.linkedin.com/in/jane-doe/recent-activity/all/") → "https://www.linkedin.com/in/jane-doe"
//   profileUrl("https://www.linkedin.com/in/")                             → null (no slug)
//   profileUrl("https://www.linkedin.com/company/neuodev/")                → null (a company)
//   profileUrl("https://www.linkedin.com/feed/")                           → null
//   profileUrl(undefined)                                                  → null (not LinkedIn)
export function profileUrl(url: string | undefined): string | null {
	if (url === undefined || !isLinkedIn(url)) return null;
	const { origin, pathname } = new URL(url);
	const parts = pathname.split("/").filter((part) => part !== "");
	const slug = parts.at(1);
	if (parts.at(0) !== "in" || slug === undefined) return null;
	return `${origin}/in/${slug}`;
}

// The address of the company page the tab is on, including its subpages (its people, its posts,
// its jobs), with anything after the slug dropped; null on any other page. The app matches it to
// a company followed whatever its form (packages/core, companies::canonical_url).
//
//   companyUrl("https://www.linkedin.com/company/neuodev/")         → "https://www.linkedin.com/company/neuodev"
//   companyUrl("https://eg.linkedin.com/company/neuodev/people/")   → "https://eg.linkedin.com/company/neuodev"
//   companyUrl("https://www.linkedin.com/company/")                 → null (no slug)
//   companyUrl("https://www.linkedin.com/in/jane-doe/")             → null (a person)
//   companyUrl(undefined)                                           → null (not LinkedIn)
export function companyUrl(url: string | undefined): string | null {
	if (url === undefined || !isLinkedIn(url)) return null;
	const { origin, pathname } = new URL(url);
	const parts = pathname.split("/").filter((part) => part !== "");
	const slug = parts.at(1);
	if (parts.at(0) !== "company" || slug === undefined) return null;
	return `${origin}/company/${slug}`;
}

// Whether the tab is on LinkedIn's people search, whose results the panel adds in bulk.
//
//   isPeopleSearch("https://www.linkedin.com/search/results/people/?keywords=recruiter") → true
//   isPeopleSearch("https://www.linkedin.com/search/results/all/?keywords=recruiter")    → false
//   isPeopleSearch("https://www.linkedin.com/in/jane-doe/")                              → false
export function isPeopleSearch(url: string | undefined): boolean {
	if (url === undefined || !isLinkedIn(url)) return false;
	return /^\/search\/results\/people\/?$/.test(new URL(url).pathname);
}

// Whether the tab is on LinkedIn's notifications, which the bell opens, whose responses to the
// user's comments the extension records (notifications.ts).
//
//   isNotifications("https://www.linkedin.com/notifications/?filter=all") → true
//   isNotifications("https://www.linkedin.com/notifications")             → true
//   isNotifications("https://www.linkedin.com/feed/")                     → false
export function isNotifications(url: string | undefined): boolean {
	if (url === undefined || !isLinkedIn(url)) return false;
	return /^\/notifications(\/|$)/.test(new URL(url).pathname);
}

// Whether the tab is on LinkedIn's "Who's viewed your profile" page, whose viewers who are leads
// the extension records (viewers.ts).
//
//   isProfileViews("https://www.linkedin.com/analytics/profile-views/") → true
//   isProfileViews("https://www.linkedin.com/me/profile-views/")        → true
//   isProfileViews("https://www.linkedin.com/analytics/recruiter-views/") → false
export function isProfileViews(url: string | undefined): boolean {
	if (url === undefined || !isLinkedIn(url)) return false;
	return /^\/(analytics|me)\/profile-views(\/|$)/.test(new URL(url).pathname);
}

// Whether the tab is on one post's page, with its comments: its own page, or the feed opened on
// it, as a notification's link opens it. The feed itself is not.
//
//   isPostPage("https://www.linkedin.com/feed/update/urn:li:activity:7517479559219392512/")    → true
//   isPostPage("https://www.linkedin.com/posts/mina-fahmi98_hr-share-7517479558535774208-H3BT/") → true
//   isPostPage("https://www.linkedin.com/feed/?highlightedUpdateUrn=urn%3Ali%3Aactivity%3A75") → true
//   isPostPage("https://www.linkedin.com/feed/")                                              → false
export function isPostPage(url: string | undefined): boolean {
	if (url === undefined || !isLinkedIn(url)) return false;
	const { pathname, searchParams } = new URL(url);
	if (/^\/(feed\/update|posts)\/[^/]+/.test(pathname)) return true;
	return /^\/feed\/?$/.test(pathname) && searchParams.has("highlightedUpdateUrn");
}

// A profile's address in the one form the app stores a lead's in (canonical_url in
// src-tauri/src/models/leads.rs), so the people on a page can be matched against the leads:
// always www, the slug lower-cased, a non-Latin slug percent-encoded with upper-case escapes.
// Null for anything that is not a person's profile.
//
//   leadUrl("https://eg.linkedin.com/in/Jane-Doe/")      → "https://www.linkedin.com/in/jane-doe"
//   leadUrl("https://www.linkedin.com/in/%d8%b3%d8%a7")  → "https://www.linkedin.com/in/%D8%B3%D8%A7"
//   leadUrl("https://www.linkedin.com/in/%zz")           → null (an escape that does not decode)
//   leadUrl("https://www.linkedin.com/company/neuodev/") → null
export function leadUrl(url: string): string | null {
	const profile = profileUrl(url);
	if (!profile) return null;
	const slug = new URL(profile).pathname.split("/").at(2);
	if (slug === undefined) return null;
	const decoded = safe(() => decodeURIComponent(slug));
	if (decoded.errored()) return null;
	// encodeURIComponent leaves ! ' ( ) * as they are; the app escapes them.
	const encoded = encodeURIComponent(decoded.unwrap().toLowerCase()).replace(
		/[!'()*]/g,
		(char) => `%${char.charCodeAt(0).toString(16).toUpperCase()}`,
	);
	return `https://www.linkedin.com/in/${encoded}`;
}

// The person's name from the tab's title, which LinkedIn sets to "<name> | LinkedIn", with an
// unread count in front when there is one; null when the title has no name.
//
//   nameFromTitle("Jane Doe | LinkedIn")      → "Jane Doe"
//   nameFromTitle("(3) Jane Doe | LinkedIn")  → "Jane Doe"
//   nameFromTitle("LinkedIn")                 → null
//   nameFromTitle(undefined)                  → null
export function nameFromTitle(title: string | undefined): string | null {
	if (title === undefined) return null;
	const name = title
		.replace(/^\(\d+\+?\)\s*/, "")
		.replace(/\s*\|\s*LinkedIn$/, "")
		.trim();
	if (name === "" || name === "LinkedIn") return null;
	return name;
}
