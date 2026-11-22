import { safe, sleep } from "@xsocial/common";

import { type ApolloPerson, person, personId, read } from "@/apollo";
import { connect, type Seen } from "@/desktop";
import { details, read as readHeader, seenOn } from "@/header";
import { leadUrl } from "@/linkedin";
import { log } from "@/log";
import { announceAdded } from "@/messages";
import { loadSettings } from "@/settings";

/**
 * Auto-add: with the setting on (settings.ts), the service worker adds the person of every page
 * you open as a lead, without the panel being open, with what the page shows about them:
 *
 * | page                  | the lead                                       | with                             |
 * | --------------------- | ---------------------------------------------- | -------------------------------- |
 * | a LinkedIn profile    | that profile, from the address                 | name, headline, location (header.ts) |
 * | an Apollo person page | the LinkedIn profile Apollo links to           | name, title, location (apollo.ts)    |
 * | anything else         | none                                           |                                  |
 *
 * Someone you removed from your leads is added back when you open their page again: the app
 * keeps no "never add" list.
 */

/**
 * Where a page's lead comes from: a LinkedIn profile, from its address, or an Apollo person
 * page, read once Apollo draws it.
 */
export type LeadTarget = { site: "linkedin"; profile: string } | { site: "apollo" };

/**
 * Finds where a page's lead comes from; null for a page without one.
 *
 *     findLeadTarget("https://www.linkedin.com/in/Jane-Doe/recent-activity/") → { site: "linkedin", profile: "https://www.linkedin.com/in/jane-doe" }
 *     findLeadTarget("https://app.apollo.io/#/people/6791…")                  → { site: "apollo" }
 *     findLeadTarget("https://www.linkedin.com/feed/")                        → null
 */
export function findLeadTarget(url: string | undefined): LeadTarget | null {
	if (url === undefined) return null;
	const profile = leadUrl(url);
	if (profile) return { site: "linkedin", profile };
	if (personId(url)) return { site: "apollo" };
	return null;
}

/**
 * How many times an Apollo person's page is read, once a second, before it is given up on:
 * Apollo draws it a moment after the address changes, and may have no LinkedIn profile for them.
 */
const APOLLO_TRIES = 15;

/**
 * How many times a LinkedIn profile's header is read, once a second, before the profile is added
 * with the title's name alone, since its address is known anyway.
 */
const HEADER_TRIES = 5;

/** How long to wait between two reads of a page not drawn yet, in milliseconds. */
const TRY_EVERY_MS = 1000;

/**
 * The address each tab was last handled at, by tab. Chrome reports a page several times as it
 * loads (the address, then "loading", then the title), and one visit is handled once; a tab that
 * has moved on also stops an Apollo page still being waited for.
 */
const handledUrlByTab = new Map<number, string>();

/**
 * Adds the lead of the page tab `tabId` opened at `url`, when auto-add is on. Called by the
 * service worker each time a tab's address changes or it starts loading.
 */
export async function handleVisit(tabId: number, url: string | undefined): Promise<void> {
	if (url === undefined || handledUrlByTab.get(tabId) === url) return;
	handledUrlByTab.set(tabId, url);
	const leadTarget = findLeadTarget(url);
	if (!leadTarget) return;
	const settings = await loadSettings();
	if (!settings.autoAdd) return;
	const seenPerson = await readSeenPerson(tabId, url, leadTarget);
	if (seenPerson) await addSeenLead(seenPerson);
}

/** Forgets tab `tabId`'s last address, as it closes. */
export function forgetClosedTab(tabId: number) {
	handledUrlByTab.delete(tabId);
}

/** Reads the person to add from the page, with what it shows about them; null when there is none. */
async function readSeenPerson(
	tabId: number,
	url: string,
	leadTarget: LeadTarget,
): Promise<Seen | null> {
	if (leadTarget.site === "linkedin") return readLinkedinPerson(tabId, url, leadTarget.profile);
	const shownPerson = await readApolloPerson(tabId, url);
	if (!shownPerson) return null;
	return { ...shownPerson, pictureUrl: null };
}

/**
 * Reads the person on the LinkedIn profile in tab `tabId`, with what its header shows once
 * LinkedIn has drawn it for this profile; with the tab title's name alone when it hasn't after a
 * few tries. Null when the tab moves on to another page first.
 */
async function readLinkedinPerson(
	tabId: number,
	url: string,
	profile: string,
): Promise<Seen | null> {
	for (let attempt = 0; attempt < HEADER_TRIES; attempt++) {
		if (handledUrlByTab.get(tabId) !== url) return null;
		const header = await readHeader(tabId);
		const shownDetails = header === null ? null : details(header);
		if (shownDetails !== null) return { profile, ...shownDetails, pictureUrl: null };
		await sleep(TRY_EVERY_MS);
	}
	if (handledUrlByTab.get(tabId) !== url) return null;
	const tab = await safe(() => chrome.tabs.get(tabId));
	if (tab.errored()) return null;
	return seenOn(tabId, profile, tab.unwrap().title);
}

/**
 * Reads the person on the Apollo page in tab `tabId`, until Apollo has drawn them; null when it
 * never does, or when the tab moves on to another page first.
 */
async function readApolloPerson(tabId: number, url: string): Promise<ApolloPerson | null> {
	for (let attempt = 0; attempt < APOLLO_TRIES; attempt++) {
		if (handledUrlByTab.get(tabId) !== url) return null;
		const page = await read(tabId);
		const shownPerson = page && page.url === url ? person(page) : null;
		if (shownPerson) return shownPerson;
		await sleep(TRY_EVERY_MS);
	}
	return null;
}

/**
 * Adds the profile unless it is a lead already, through a connection opened for this alone, and
 * tells an open panel. Asks nothing of an app that doesn't work with this extension's version,
 * as the panel does (panel/connection.ts). Failures are only logged: there is no window here to
 * show them in, and the panel shows where the profile stands when it is opened.
 */
async function addSeenLead(seenPerson: Seen): Promise<void> {
	const profile = seenPerson.profile;
	const app = connect();
	const addResult = await safe(async () => {
		const versions = await app.checkVersion();
		if (!versions.current) return false;
		const existingLead = await app.findLead(profile);
		if (existingLead) return false;
		await app.addLead(seenPerson);
		return true;
	});
	app.close();
	if (addResult.errored()) {
		return log("warn", "lead-add-failed", { profile, message: addResult.error().message });
	}
	if (!addResult.unwrap()) return;
	log("info", "lead-added", { profile });
	await announceAdded(profile);
}
