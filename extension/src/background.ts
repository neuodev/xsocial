import { safeAsync } from "@xsocial/common";
import { type Captured, Message } from "@/messages";

// The extension's service worker: it receives every request content.ts forwards and takes
// HTML snapshots of LinkedIn tabs. Chrome stops it after ~30 seconds without events and
// starts it again on the next one, so anything kept here in memory is short-lived; a steady
// stream of LinkedIn requests keeps it awake while you browse.
//
// To look around while developing: chrome://extensions → Xsocial → "service worker" opens
// its DevTools, where the console has `xsocial.requests` and `await xsocial.snapshot(tabId)`.

type Entry = { tabId: number; request: Captured };

// The latest requests from every LinkedIn tab, oldest first, capped so a long session cannot
// grow without bound: with LIMIT 200, the 201st request drops the 1st.
const LIMIT = 200;
const requests: Entry[] = [];

function received(entry: Entry) {
	requests.push(entry);
	if (requests.length > LIMIT) requests.splice(0, requests.length - LIMIT);
	const { method, status, url } = entry.request;
	console.debug(`[tab ${entry.tabId}] ${method} ${status} ${url}`);
}

chrome.runtime.onMessage.addListener((raw, sender) => {
	const message = Message.safeParse(raw);
	if (!message.success) return;
	const tabId = sender.tab?.id;
	if (tabId === undefined) return;
	received({ tabId, request: message.data.request });
});

// The page's live DOM as HTML, as it is now, after LinkedIn's scripts have rendered it (not
// the HTML the server first sent). Null when the tab is not a LinkedIn page, or has closed.
async function snapshot(tabId: number) {
	const injected = await safeAsync(() =>
		chrome.scripting.executeScript({
			target: { tabId },
			func: () => ({
				url: window.location.href,
				title: document.title,
				html: document.documentElement.outerHTML,
				takenAt: Date.now(),
			}),
		}),
	);
	if (injected.errored()) return null;
	return injected.unwrap().at(0)?.result ?? null;
}

// Clicking the toolbar icon snapshots the current tab, for now into the console.
chrome.action.onClicked.addListener(async (tab) => {
	if (tab.id === undefined) return;
	const page = await snapshot(tab.id);
	if (!page) return console.warn("Xsocial reads LinkedIn pages only");
	console.info(`${page.title}: ${page.html.length} characters of HTML`, page);
});

Object.assign(globalThis, { xsocial: { requests, snapshot } });
