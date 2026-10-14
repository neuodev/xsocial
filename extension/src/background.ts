import { isLinkedIn } from "@/linkedin";
import { type Captured, capture, unwatch, watch } from "@/network";
import { recordEngaged } from "@/record";
import { snapshot } from "@/snapshot";
import { closed, visited } from "@/visit";

// The extension's service worker. It records every LinkedIn tab's API calls through the
// debugger (network.ts), and among them the user's own reactions, comments and reposts on their
// leads' posts, which it
// records on their proposals in the app (record.ts); reads a tab's rendered HTML on demand
// (snapshot.ts), adds the person
// of each LinkedIn profile or Apollo person page you open when auto-add is on (visit.ts), and
// opens the side panel (src/panel) when you click the toolbar icon. Nothing is injected into
// LinkedIn's or Apollo's pages.
//
// Chrome keeps a service worker alive while it has a debugger attached, so the requests below
// stay in memory while you browse LinkedIn; they are gone once the last LinkedIn tab closes.
//
// To look around while developing: chrome://extensions → Xsocial → "service worker" opens
// its DevTools, where the console has `xsocial.requests` and `await xsocial.snapshot(tabId)`.

type Entry = { tabId: number; request: Captured };

// The latest requests from every LinkedIn tab, oldest first, capped so a long session cannot
// grow without bound: with LIMIT 200, the 201st request drops the 1st.
const LIMIT = 200;
const requests: Entry[] = [];

capture((entry) => {
	requests.push(entry);
	if (requests.length > LIMIT) requests.splice(0, requests.length - LIMIT);
	const { method, status, url } = entry.request;
	console.debug(`[tab ${entry.tabId}] ${method} ${status} ${url}`);
	void recordEngaged(entry.request);
});

// The toolbar icon opens the side panel, docked beside the page rather than over it.
void chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });

// Follows each tab as it moves: recording starts when it reaches LinkedIn, stops when it
// leaves. The debugger stays attached across LinkedIn's own page loads, so it only misses the
// very first request of a tab that opens straight onto LinkedIn.
//
// The same moments start auto-add (visit.ts), on LinkedIn and on Apollo alike.
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
	if (change.url === undefined && change.status !== "loading") return;
	void visited(tabId, tab.url);
	if (isLinkedIn(tab.url)) void watch(tabId);
	else void unwatch(tabId);
});

chrome.tabs.onRemoved.addListener(closed);

// LinkedIn tabs already open when the extension starts (installed, updated, browser opened).
void chrome.tabs.query({ url: "https://*.linkedin.com/*" }).then((tabs) => {
	for (const tab of tabs) if (tab.id !== undefined) void watch(tab.id);
});

Object.assign(globalThis, { xsocial: { requests, snapshot } });
