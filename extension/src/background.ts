import { type Captured, capture, unwatch, watch } from "@/network";
import { snapshot } from "@/snapshot";

// The extension's service worker, and its only script: nothing is injected into LinkedIn's
// pages. It records every LinkedIn tab's API calls through the debugger (network.ts) and reads
// a tab's rendered HTML on demand (snapshot.ts).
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
});

// linkedin.com and its subdomains, the sites the manifest grants. Tabs on other sites come
// without a URL (the extension may not see them), which is not LinkedIn either.
//
//   isLinkedIn("https://www.linkedin.com/in/jane/") → true
//   isLinkedIn("https://linkedin.com/feed/")        → true
//   isLinkedIn("https://notlinkedin.com/")          → false
//   isLinkedIn(undefined)                           → false
function isLinkedIn(url: string | undefined): boolean {
	if (url === undefined || !URL.canParse(url)) return false;
	return /(^|\.)linkedin\.com$/.test(new URL(url).hostname);
}

// Follows each tab as it moves: recording starts when it reaches LinkedIn, stops when it
// leaves. The debugger stays attached across LinkedIn's own page loads, so it only misses the
// very first request of a tab that opens straight onto LinkedIn.
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
	if (change.url === undefined && change.status !== "loading") return;
	if (isLinkedIn(tab.url)) void watch({ tabId, force: false });
	else void unwatch(tabId);
});

// LinkedIn tabs already open when the extension starts (installed, updated, browser opened).
void chrome.tabs.query({ url: "https://*.linkedin.com/*" }).then((tabs) => {
	for (const tab of tabs) if (tab.id !== undefined) void watch({ tabId: tab.id, force: false });
});

// Clicking the toolbar icon on a LinkedIn tab records it again if you had closed the debugging
// bar, and snapshots its HTML, for now into the console.
chrome.action.onClicked.addListener(async (tab) => {
	if (tab.id === undefined || !isLinkedIn(tab.url)) return;
	await watch({ tabId: tab.id, force: true });
	const page = await snapshot(tab.id);
	if (!page) return;
	console.info(`${page.title}: ${page.html.length} characters of HTML`, page);
});

Object.assign(globalThis, { xsocial: { requests, snapshot } });
