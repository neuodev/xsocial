import { channelFor } from "@/channel";
import { sduiIdOf } from "@/engaged";
import { isLinkedIn, isNotifications } from "@/linkedin";
import { type Context, log, serveFlush } from "@/log";
import { type Captured, capture, type OnCaptured, readPage } from "@/network";
import { recordEngaged, recordResponses } from "@/record";
import { reloadOnRebuild } from "@/reload";
import { snapshot } from "@/snapshot";
import { closed, visited } from "@/visit";

// The extension's service worker. It reads what LinkedIn tabs send and show (network.ts): each
// request through chrome.webRequest, and each page once it has loaded; and among them what the
// user does and already did on their leads' posts and comments, which it records in the app as
// engagements, and what people did in answer to the user's comments, as LinkedIn's
// notifications page tells it (record.ts). It also adds the person of each LinkedIn profile or Apollo person
// page you open when auto-add is on (visit.ts), and opens the side panel (src/panel) when you
// click the toolbar icon. Nothing runs in LinkedIn's or Apollo's own scripts.
//
// Everything it does is logged (log.ts), kept in IndexedDB for a week, and exported from the
// panel's settings.
//
// To look around while developing: chrome://extensions → Xsocial → "service worker" opens
// its DevTools, where the console has `xsocial.requests` and `await xsocial.snapshot(tabId)`.

type Entry = { tabId: number; request: Captured };

// The latest requests from every LinkedIn tab, oldest first, capped so a long session cannot
// grow without bound: with LIMIT 200, the 201st request drops the 1st. Pages are not kept: they
// run to megabytes each, and are read again on the next load.
const LIMIT = 200;
const requests: Entry[] = [];

log("info", "worker-started", { version: chrome.runtime.getManifest().version });
// Answers the panel's request to write the log before it exports it (panel/logs.tsx).
serveFlush();

// The dev copy reloads itself each time `pnpm extension dev` rebuilds it (reload.ts).
const reloadPort = channelFor(import.meta.env.MODE).reloadPort;
if (reloadPort !== null) reloadOnRebuild(reloadPort);

const onCaptured: OnCaptured = (entry) => {
	if (entry.request.kind === "request") {
		requests.push(entry);
		if (requests.length > LIMIT) requests.splice(0, requests.length - LIMIT);
		// More notifications loading, as the user scrolls, or the bell's new ones.
		if (onNotifications.has(entry.tabId)) readSoon(entry.tabId);
	}
	log("debug", `${entry.request.kind}-captured`, described(entry));
	void recordEngaged(entry.request);
	void recordResponses(entry.request);
};

// The tabs on LinkedIn's notifications page, whose page is read again as it changes: LinkedIn
// opens it from the bell without loading a page, and loads more of it as the user scrolls,
// neither of which `complete` reports. A tab is known from when it opens the page, so one that
// was on it before the service worker started is known once it loads or moves again.
const onNotifications = new Set<number>();

// How long a notifications tab must be quiet before its page is read again: LinkedIn draws the
// cards after the requests that bring them, and a scroll makes several in a row, read once.
const QUIET_FOR = 1500;

// Each notifications tab's read waiting for it to be quiet, by tab.
const waiting = new Map<number, ReturnType<typeof setTimeout>>();

// Reads the tab's page once it has been quiet for QUIET_FOR, putting off a read already
// waiting.
function readSoon(tabId: number) {
	clearTimeout(waiting.get(tabId));
	const read = () => {
		waiting.delete(tabId);
		void readPage({ tabId, onCaptured });
	};
	waiting.set(tabId, setTimeout(read, QUIET_FOR));
}

// Notes whether the tab is on LinkedIn's notifications now, after it moved to `url`.
function follow(tabId: number, url: string | undefined) {
	if (isNotifications(url)) onNotifications.add(tabId);
	else onNotifications.delete(tabId);
}

capture(onCaptured);

// How much of an action request to log: enough to see what LinkedIn sent, short of a long
// comment's whole text.
const ACTION_BODY = 2_000;

// A captured request or page as the log keeps it: what it was and how big its bodies were, not
// the bodies themselves, which run to megabytes; but for LinkedIn's action requests (a
// reaction, a comment, a repost: engaged.ts), the start of what was sent, to see why one was
// not read.
//
//   { tabId: 42, kind: "request", method: "POST", status: 200,
//     url: "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=…",
//     sduiId: "com.linkedin.sdui.reactions.create", requestBytes: 912, responseBytes: null,
//     requestBody: "{\"requestId\":\"com.linkedin.sdui.reactions.create\",…" }
function described({ tabId, request }: Entry): Context {
	const { kind, method, status, url, requestBody, responseBody } = request;
	const summary = {
		tabId,
		kind,
		method,
		status,
		url,
		requestBytes: requestBody?.length ?? null,
		responseBytes: responseBody?.length ?? null,
	};
	const sduiId = sduiIdOf(url);
	if (sduiId === null) return summary;
	return { ...summary, sduiId, requestBody: requestBody?.slice(0, ACTION_BODY) ?? null };
}

// The toolbar icon opens the side panel, docked beside the page rather than over it.
void chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });

// Follows each tab as it moves: once a LinkedIn page has loaded, its page is read for what the
// user already did on the posts it shows. A page LinkedIn changes in place, as its feed and
// its own links do, is not loaded again, so it is not read again; what the user does there is
// still seen in its requests. The notifications page is the exception: it is read whenever the
// tab moves to it, and again as it changes (`readSoon`).
//
// The same moments start auto-add (visit.ts), on LinkedIn and on Apollo alike.
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
	if (change.url !== undefined || change.status === "loading") void visited(tabId, tab.url);
	if (change.url !== undefined || change.status === "complete") follow(tabId, tab.url);
	if (change.url !== undefined && isNotifications(change.url)) readSoon(tabId);
	if (change.status === "complete" && isLinkedIn(tab.url)) void readPage({ tabId, onCaptured });
});

chrome.tabs.onRemoved.addListener((tabId) => {
	onNotifications.delete(tabId);
	clearTimeout(waiting.get(tabId));
	waiting.delete(tabId);
	closed(tabId);
});

Object.assign(globalThis, { xsocial: { requests, snapshot } });
