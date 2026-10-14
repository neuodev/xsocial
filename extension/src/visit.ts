import { safeAsync } from "@xsocial/common";

import { type ApolloPerson, person, personId, read } from "@/apollo";
import { connect, type Seen } from "@/desktop";
import { details, read as readHeader, seenOn } from "@/header";
import { leadUrl } from "@/linkedin";
import { log } from "@/log";
import { announceAdded } from "@/messages";
import { loadSettings } from "@/settings";

// Auto-add: with the setting on (settings.ts), the service worker adds the person of every page
// you open as a lead, without the panel being open, with what the page shows about them:
//
// | page                  | the lead                                       | with                             |
// | --------------------- | ---------------------------------------------- | -------------------------------- |
// | a LinkedIn profile    | that profile, from the address                 | name, headline, location (header.ts) |
// | an Apollo person page | the LinkedIn profile Apollo links to           | name, title, location (apollo.ts)    |
// | anything else         | none                                           |                                  |
//
// Someone you removed from your leads is added back when you open their page again: the app
// keeps no "never add" list.

// Where a page's lead comes from; null for a page without one.
//
//   target("https://www.linkedin.com/in/Jane-Doe/recent-activity/") → { site: "linkedin", profile: "https://www.linkedin.com/in/jane-doe" }
//   target("https://app.apollo.io/#/people/6791…")                  → { site: "apollo" }
//   target("https://www.linkedin.com/feed/")                        → null
export type Target = { site: "linkedin"; profile: string } | { site: "apollo" };

export function target(url: string | undefined): Target | null {
	if (url === undefined) return null;
	const profile = leadUrl(url);
	if (profile) return { site: "linkedin", profile };
	if (personId(url)) return { site: "apollo" };
	return null;
}

// Apollo draws a person's page a moment after the address changes: it is read once a second,
// for up to 15 seconds, then given up on (Apollo may have no LinkedIn profile for them).
const APOLLO_TRIES = 15;
// A LinkedIn profile's header too, for up to 5 seconds; then the profile is added with the
// title's name alone, since its address is known anyway.
const HEADER_TRIES = 5;
const WAIT_MS = 1000;

// The address each tab was last handled at. Chrome reports a page several times as it loads
// (the address, then "loading", then the title), and one visit is handled once; a tab that has
// moved on also stops an Apollo page still being waited for.
const handled = new Map<number, string>();

// Called by the service worker each time a tab's address changes or it starts loading.
export async function visited(tabId: number, url: string | undefined): Promise<void> {
	if (url === undefined || handled.get(tabId) === url) return;
	handled.set(tabId, url);
	const found = target(url);
	if (!found) return;
	if (!(await loadSettings()).autoAdd) return;
	const seen = await seenOf(tabId, url, found);
	if (seen) await add(seen);
}

export function closed(tabId: number) {
	handled.delete(tabId);
}

// The person to add from the page, with what it shows about them; null when there is none.
async function seenOf(tabId: number, url: string, found: Target): Promise<Seen | null> {
	if (found.site === "linkedin") return linkedinPerson(tabId, url, found.profile);
	const shown = await apolloPerson(tabId, url);
	if (!shown) return null;
	return { ...shown, pictureUrl: null };
}

// The person on the LinkedIn profile in tab `tabId`, with what its header shows once LinkedIn
// has drawn it for this profile; with the tab title's name alone when it has not after a few
// tries. Null when the tab moves on to another page first.
async function linkedinPerson(tabId: number, url: string, profile: string): Promise<Seen | null> {
	for (let attempt = 0; attempt < HEADER_TRIES; attempt++) {
		if (handled.get(tabId) !== url) return null;
		const header = await readHeader(tabId);
		const shown = header === null ? null : details(header);
		if (shown !== null) return { profile, ...shown, pictureUrl: null };
		await new Promise((resolve) => setTimeout(resolve, WAIT_MS));
	}
	if (handled.get(tabId) !== url) return null;
	const tab = await safeAsync(() => chrome.tabs.get(tabId));
	if (tab.errored()) return null;
	return seenOn(tabId, profile, tab.unwrap().title);
}

// The person on the Apollo page in tab `tabId`, read until Apollo has drawn them; null when it
// never does, or when the tab moves on to another page first.
async function apolloPerson(tabId: number, url: string): Promise<ApolloPerson | null> {
	for (let attempt = 0; attempt < APOLLO_TRIES; attempt++) {
		if (handled.get(tabId) !== url) return null;
		const page = await read(tabId);
		const shown = page && page.url === url ? person(page) : null;
		if (shown) return shown;
		await new Promise((resolve) => setTimeout(resolve, WAIT_MS));
	}
	return null;
}

// Adds the profile unless it is a lead already, through a connection opened for this alone, and
// tells an open panel. Asks nothing of an app that does not work with this extension's version,
// as the panel does (panel/connection.ts). Failures are only logged: there is no window here to
// show them in, and the panel shows where the profile stands when it is opened.
async function add(seen: Seen): Promise<void> {
	const { profile } = seen;
	const app = connect();
	const done = await safeAsync(async () => {
		if (!(await app.checkVersion()).current) return false;
		if (await app.findLead(profile)) return false;
		await app.addLead(seen);
		return true;
	});
	app.close();
	if (done.errored()) {
		return log("warn", "lead-add-failed", { profile, message: done.error().message });
	}
	if (!done.unwrap()) return;
	log("info", "lead-added", { profile });
	await announceAdded(profile);
}
