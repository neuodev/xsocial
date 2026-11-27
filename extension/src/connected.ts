import { type ConnectionState, safe } from "@xsocial/common";

import { decideConnectionState, gatherConnectionClues } from "@/connection";
import { type ConnectionReading, connect } from "@/desktop";
import { leadUrl } from "@/linkedin";
import { log } from "@/log";

// Tells the app how the user stands to the person of each LinkedIn profile opened (docs/warm.md,
// §5), as the page shows it, for the lead's stage: read from the profile's top card
// (connection.ts) once the page is quiet, and again after each request the tab makes, so
// clicking Connect is read as `invited` within seconds, once LinkedIn redraws Pending. A reading
// goes to the app only when it differs from the last one told for that profile; the app counts
// only the profiles that are leads, the others for nothing. The service worker (background.ts)
// hands it each tab's moves and requests.

/**
 * How long a profile's tab must be quiet before its connection is read, in milliseconds:
 * LinkedIn redraws the top card after the requests that change it (Connect sends one), and a
 * page loading makes several in a row, read once.
 */
const QUIET_FOR_MS = 1500;

/** The profile each tab is on, in the form the app stores a lead's in, by tab. */
const profileByTab = new Map<number, string>();

/** Each profile tab's read waiting for the tab to be quiet, by tab. */
const readWaitingByTab = new Map<number, ReturnType<typeof setTimeout>>();

/**
 * The last state told the app for each profile, by profile, so a page read again with nothing
 * changed sends nothing. The service worker forgets it as it sleeps, telling each once more.
 */
const toldStateByProfile = new Map<string, ConnectionState>();

/**
 * Follows the tab as it moves to `url`: on a person's profile, its connection is read once the
 * page is quiet; anywhere else, the tab is forgotten.
 */
export function followProfileTab(tabId: number, url: string | undefined) {
	if (url === undefined) return forgetProfileTab(tabId);
	const profile = leadUrl(url);
	if (profile === null) return forgetProfileTab(tabId);
	profileByTab.set(tabId, profile);
	readConnectionSoon(tabId);
}

/** Reads the connection again once a profile tab that made a request is quiet; any other passes. */
export function readAfterRequest(tabId: number): void {
	if (profileByTab.has(tabId)) readConnectionSoon(tabId);
}

/** Forgets a tab, and the read waiting for it, as it leaves a profile or closes. */
export function forgetProfileTab(tabId: number): void {
	profileByTab.delete(tabId);
	clearTimeout(readWaitingByTab.get(tabId));
	readWaitingByTab.delete(tabId);
}

/** Records the tab's connection once it has been quiet for QUIET_FOR_MS, putting off one waiting. */
function readConnectionSoon(tabId: number): void {
	clearTimeout(readWaitingByTab.get(tabId));
	const recordQuietConnection = () => {
		readWaitingByTab.delete(tabId);
		void recordConnection(tabId);
	};
	readWaitingByTab.set(tabId, setTimeout(recordQuietConnection, QUIET_FOR_MS));
}

/**
 * Reads the connection the tab's profile shows, and tells the app when it differs from the last
 * one told; nothing when the page tells nothing (one's own profile, a layout not known).
 */
async function recordConnection(tabId: number): Promise<void> {
	const profile = profileByTab.get(tabId);
	if (profile === undefined) return;
	const state = await readConnection(tabId, profile);
	if (state === null || toldStateByProfile.get(profile) === state) return;
	const reading: ConnectionReading = {
		leadUrl: profile,
		state,
		source: "page",
		seenAt: Date.now(),
	};
	const isTold = await tellApp(reading);
	if (isTold) toldStateByProfile.set(profile, state);
}

/**
 * Reads the connection the profile `profile` shows in tab `tabId`, by running
 * `gatherConnectionClues` in the page (the extension's isolated world, reading the DOM only);
 * null when the tab is gone, not on LinkedIn, or shows nothing to tell by.
 */
async function readConnection(tabId: number, profile: string): Promise<ConnectionState | null> {
	const injected = await safe(() =>
		chrome.scripting.executeScript({
			target: { tabId },
			func: gatherConnectionClues,
			args: [new URL(profile).pathname],
		}),
	);
	if (injected.errored()) return null;
	const clues = injected.unwrap().at(0)?.result;
	if (!clues) return null;
	return decideConnectionState(clues);
}

/**
 * Tells the app one reading, on a connection opened for it alone; asks nothing of an app that does
 * not work with this extension's version. Whether the app took it; a failure only logged, with
 * no window here to show it in, so the next read of the page tries again.
 */
async function tellApp(reading: ConnectionReading): Promise<boolean> {
	const app = connect();
	const told = await safe(async () => {
		const versions = await app.checkVersion();
		if (!versions.current) {
			log("warn", "app-version-mismatch", {
				bundled: versions.bundled,
				installed: versions.installed,
			});
			return false;
		}
		const recordedCount = await app.recordConnections([reading]);
		log("info", "connection-recorded", { ...reading, recorded: recordedCount });
		return true;
	});
	app.close();
	const error = told.error();
	if (error) {
		log("error", "connection-unrecorded", { leadUrl: reading.leadUrl, message: error.message });
		return false;
	}
	return told.unwrap();
}
