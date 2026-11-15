/**
 * What the panel reads from the address of the page beside it (the extension's tab, the window's
 * in-app browser), without touching the page.
 */

/**
 * linkedin.com and its subdomains.
 *
 *   isLinkedIn("https://www.linkedin.com/in/jane/") → true
 *   isLinkedIn("https://linkedin.com/feed/")        → true
 *   isLinkedIn("https://notlinkedin.com/")          → false
 *   isLinkedIn(undefined)                           → false
 */
export function isLinkedIn(url: string | undefined): boolean {
	if (url === undefined || !URL.canParse(url)) return false;
	return /(^|\.)linkedin\.com$/.test(new URL(url).hostname);
}

/**
 * The address of the person's profile the page is, including its subpages (their activity,
 * their experience), with anything after the slug dropped; null on any other page. The app
 * matches it to a lead whatever its form (canonical_url in src-tauri/src/models/leads.rs).
 *
 *   profileUrl("https://www.linkedin.com/in/jane-doe/")                    → "https://www.linkedin.com/in/jane-doe"
 *   profileUrl("https://www.linkedin.com/in/jane-doe/recent-activity/all/") → "https://www.linkedin.com/in/jane-doe"
 *   profileUrl("https://www.linkedin.com/in/")                             → null (no slug)
 *   profileUrl("https://www.linkedin.com/company/neuodev/")                → null (a company)
 *   profileUrl("https://www.linkedin.com/feed/")                           → null
 *   profileUrl(undefined)                                                  → null (not LinkedIn)
 */
export function profileUrl(url: string | undefined): string | null {
	if (url === undefined || !isLinkedIn(url)) return null;
	const { origin, pathname } = new URL(url);
	const parts = pathname.split("/").filter((part) => part !== "");
	const slug = parts.at(1);
	if (parts.at(0) !== "in" || slug === undefined) return null;
	return `${origin}/in/${slug}`;
}

/**
 * The person's name from the page's title, which LinkedIn sets to "<name> | LinkedIn", with an
 * unread count in front when there is one; null when the title has no name.
 *
 *   nameFromTitle("Jane Doe | LinkedIn")      → "Jane Doe"
 *   nameFromTitle("(3) Jane Doe | LinkedIn")  → "Jane Doe"
 *   nameFromTitle("LinkedIn")                 → null
 *   nameFromTitle(undefined)                  → null
 */
export function nameFromTitle(title: string | undefined): string | null {
	if (title === undefined) return null;
	const name = title
		.replace(/^\(\d+\+?\)\s*/, "")
		.replace(/\s*\|\s*LinkedIn$/, "")
		.trim();
	if (name === "" || name === "LinkedIn") return null;
	return name;
}

/**
 * The address of the company page the page is, including its subpages (its people, its posts,
 * its jobs), with anything after the slug dropped; null on any other page. The app matches it to
 * a company followed whatever its form (packages/core, companies::canonical_url).
 *
 *   companyUrl("https://www.linkedin.com/company/neuodev/")         → "https://www.linkedin.com/company/neuodev"
 *   companyUrl("https://eg.linkedin.com/company/neuodev/people/")   → "https://eg.linkedin.com/company/neuodev"
 *   companyUrl("https://www.linkedin.com/company/")                 → null (no slug)
 *   companyUrl("https://www.linkedin.com/in/jane-doe/")             → null (a person)
 *   companyUrl(undefined)                                           → null (not LinkedIn)
 */
export function companyUrl(url: string | undefined): string | null {
	if (url === undefined || !isLinkedIn(url)) return null;
	const { origin, pathname } = new URL(url);
	const parts = pathname.split("/").filter((part) => part !== "");
	const slug = parts.at(1);
	if (parts.at(0) !== "company" || slug === undefined) return null;
	return `${origin}/company/${slug}`;
}
