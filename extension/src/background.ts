import { channelFor } from "@/channel";
import { followProfileTab, forgetProfileTab, readAfterRequest } from "@/connected";
import { sduiIdOf } from "@/engaged";
import { isLinkedIn, isNotifications, isPostPage, isProfileViews } from "@/linkedin";
import { type Context, log, serveFlush } from "@/log";
import { forgetMark } from "@/marks";
import { type Captured, capture, type OnCaptured, readPage } from "@/network";
import { completeReplies, recordEngaged, recordResponses, recordViews } from "@/record";
import { reloadOnRebuild } from "@/reload";
import { snapshot } from "@/snapshot";
import { forgetClosedTab, handleVisit } from "@/visit";
import { forgetTab, recordLoad, sendQueue } from "@/visits";

/**
 * The extension's service worker.
 *
 * - It reads what LinkedIn tabs send and show (network.ts): each request through
 *   chrome.webRequest, and each page once it has loaded. Among them, what the user does and
 *   already did on their leads' posts and comments, which it records in the app as engagements,
 *   and what people did in answer to the user's comments, as LinkedIn's notifications page tells
 *   it (record.ts).
 * - It adds the person of each LinkedIn profile or Apollo person page you open, when auto-add is
 *   on (visit.ts), and tells the app how you stand to them as the profile shows it: connected,
 *   invited or not connected, read again as the page changes (connected.ts).
 * - It records each LinkedIn page the account views, as Xsocial's or the member's own
 *   (visits.ts).
 * - It opens the side panel (src/panel) when you click the toolbar icon.
 *
 * Nothing runs in LinkedIn's or Apollo's own scripts. Everything it does is logged (log.ts), kept
 * in IndexedDB for a week, and exported from the panel's settings.
 *
 * To look around while developing: chrome://extensions → Xsocial → "service worker" opens its
 * DevTools, where the console has `xsocial.requests` and `await xsocial.snapshot(tabId)`.
 */

/** A request a LinkedIn tab made, with the tab it came from. */
type Entry = { tabId: number; request: Captured };

/**
 * How many of the latest requests from every LinkedIn tab are kept, oldest first, so a long
 * session can't grow without bound: the 201st request drops the 1st. Pages aren't kept: they run
 * to megabytes each, and are read again on the next load.
 */
const MAX_KEPT_REQUESTS = 200;

/** The latest requests from every LinkedIn tab, oldest first. */
const keptRequests: Entry[] = [];

log("info", "worker-started", { version: chrome.runtime.getManifest().version });
// Answers the panel's request to write the log before it exports it (panel/logs.tsx).
serveFlush();

// The dev copy reloads itself each time `pnpm extension dev` rebuilds it (reload.ts).
const reloadPort = channelFor(import.meta.env.MODE).reloadPort;
if (reloadPort !== null) reloadOnRebuild(reloadPort);

// Sends the visits a worker that slept left queued.
void sendQueue();

/** Keeps each request a tab makes, follows the pages that load more, and records what it shows. */
const onCaptured: OnCaptured = (entry) => {
	if (entry.request.kind === "request") {
		keptRequests.push(entry);
		if (keptRequests.length > MAX_KEPT_REQUESTS) {
			keptRequests.splice(0, keptRequests.length - MAX_KEPT_REQUESTS);
		}
		// More notifications or replies loading, as the user scrolls or opens them.
		if (followedTabs.has(entry.tabId)) readPageSoon(entry.tabId);
		// A profile's top card changing, as the user clicks Connect.
		readAfterRequest(entry.tabId);
	}
	log("debug", `${entry.request.kind}-captured`, describeEntry(entry));
	void recordCapturedRequest(entry.request);
};

/**
 * Records what a request or page shows, in turn: the user's own engagements first, so a reply a
 * post's page shows under the user's comment finds that comment recorded; then the responses to
 * them; then the whole text of the replies among those; then the views of the user's profile.
 */
async function recordCapturedRequest(request: Captured) {
	await recordEngaged(request);
	await recordResponses(request);
	await completeReplies(request);
	await recordViews(request);
}

/**
 * The tabs on a page that is read again as it changes:
 *
 * - LinkedIn's notifications, which the bell opens without loading a page, and which load more
 *   as the user scrolls;
 * - a post's page, which a notification opens the same way, and whose replies load as the user
 *   opens them;
 * - "Who's viewed your profile", which a notification opens too, and which loads more viewers as
 *   the user scrolls.
 *
 * None of these is reported `complete`. A tab is known from when it moves to the page, so one
 * that was on it before the service worker started is known once it loads or moves again.
 */
const followedTabs = new Set<number>();

/** Decides whether a page is one to follow as it changes. */
function isFollowed(url: string | undefined): boolean {
	return isNotifications(url) || isPostPage(url) || isProfileViews(url);
}

/**
 * How long a followed tab must be quiet before its page is read again, in milliseconds:
 * LinkedIn draws what it loads after the requests that bring it, and a scroll makes several in a
 * row, read once.
 */
const QUIET_FOR_MS = 1500;

/** Each followed tab's read waiting for the tab to be quiet, by tab. */
const readWaitingByTab = new Map<number, ReturnType<typeof setTimeout>>();

/** Reads the tab's page once it has been quiet for QUIET_FOR_MS, putting off a read already waiting. */
function readPageSoon(tabId: number) {
	clearTimeout(readWaitingByTab.get(tabId));
	const readQuietPage = () => {
		readWaitingByTab.delete(tabId);
		void readPage({ tabId, onCaptured });
	};
	readWaitingByTab.set(tabId, setTimeout(readQuietPage, QUIET_FOR_MS));
}

/** Notes whether the tab is on a page to follow now, after it moved to `url`. */
function followTab(tabId: number, url: string | undefined) {
	if (isFollowed(url)) followedTabs.add(tabId);
	else followedTabs.delete(tabId);
}

capture(onCaptured);

/**
 * How much of an action request is logged, in characters: enough to see what LinkedIn sent,
 * short of a long comment's whole text.
 */
const MAX_LOGGED_ACTION_CHARS = 2_000;

/**
 * Describes a captured request or page as the log keeps it: what it was, and how big its bodies
 * were, not the bodies themselves, which run to megabytes. For LinkedIn's action requests (a
 * reaction, a comment, a repost: engaged.ts), it keeps the start of what was sent, to see why
 * one wasn't read.
 *
 *     { tabId: 42, kind: "request", method: "POST", status: 200,
 *       url: "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=…",
 *       sduiId: "com.linkedin.sdui.reactions.create", requestBytes: 912, responseBytes: null,
 *       requestBody: "{\"requestId\":\"com.linkedin.sdui.reactions.create\",…" }
 */
function describeEntry({ tabId, request }: Entry): Context {
	const entrySummary = {
		tabId,
		kind: request.kind,
		method: request.method,
		status: request.status,
		url: request.url,
		requestBytes: request.requestBody?.length ?? null,
		responseBytes: request.responseBody?.length ?? null,
	};
	const sduiId = sduiIdOf(request.url);
	if (sduiId === null) return entrySummary;
	return {
		...entrySummary,
		sduiId,
		requestBody: request.requestBody?.slice(0, MAX_LOGGED_ACTION_CHARS) ?? null,
	};
}

// The toolbar icon opens the side panel, docked beside the page rather than over it.
void chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });

/**
 * Follows each tab as it moves:
 *
 * - Each address it moves to is a visit, recorded when it is a LinkedIn page (visits.ts), and
 *   starts auto-add (visit.ts), on LinkedIn and on Apollo alike.
 * - Once a LinkedIn page has loaded, its page is read for what the user already did on the posts
 *   it shows. A page LinkedIn changes in place, as its feed and its own links do, isn't loaded
 *   again, so it isn't read again; what the user does there is still seen in its requests.
 * - The notifications page, a post's page and the profile-views page are read whenever the tab
 *   moves to them, and again as they change (`readPageSoon`).
 * - A person's profile has its connection read as the tab moves to it and once it has loaded,
 *   and again after each request it makes (connected.ts).
 */
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
	if (change.url !== undefined) void recordLoad(tabId, change.url);
	if (change.url !== undefined || change.status === "loading") void handleVisit(tabId, tab.url);
	if (change.url !== undefined || change.status === "complete") {
		followTab(tabId, tab.url);
		followProfileTab(tabId, tab.url);
	}
	if (change.url !== undefined && isFollowed(change.url)) readPageSoon(tabId);
	if (change.status === "complete" && isLinkedIn(tab.url)) void readPage({ tabId, onCaptured });
});

/** Forgets everything kept about a tab, as it closes. */
chrome.tabs.onRemoved.addListener((tabId) => {
	followedTabs.delete(tabId);
	clearTimeout(readWaitingByTab.get(tabId));
	readWaitingByTab.delete(tabId);
	forgetProfileTab(tabId);
	forgetClosedTab(tabId);
	forgetTab(tabId);
	void forgetMark(tabId);
});

Object.assign(globalThis, { xsocial: { requests: keptRequests, snapshot } });
