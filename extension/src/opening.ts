import type { VisitOrigin } from "@xsocial/common";

import { isLinkedIn } from "@/linkedin";
import { markTab } from "@/marks";

/**
 * Opens a page for Xsocial, marking its tab first when it is a LinkedIn page, so the service
 * worker counts its load as Xsocial's visit (docs/visits.md, §2).
 *
 * Every LinkedIn page the extension opens comes through here: the side panel's (review cards, a
 * company's leads, viewers) and the links in its agent's answers. The app's window opens its
 * own in the default browser and records them itself (docs/visits.md, §2).
 */

/** Where the page opens: in the active tab, replacing what it shows, or in a new tab. */
type Placement = "active" | "new";

/** A page to open for Xsocial. */
export type XsocialOpen = {
	url: string;
	/** Where in Xsocial it is opened from. */
	origin: VisitOrigin;
	placement: Placement;
};

/**
 * Opens `open.url` in the tab `open.placement` names, marked with `open.origin` when it is a
 * LinkedIn page.
 *
 * The tab is marked before it is sent to the page, so its first load always finds the mark: a
 * new tab is made empty, marked, then sent to the address. The active tab falls back to a new one
 * when the window has none. A page opened in a new tab brings its window to the front, as the
 * user clicked it in another app.
 */
export async function openForXsocial(open: XsocialOpen): Promise<void> {
	const tabId = await findTabToOpenIn(open.placement);
	if (isLinkedIn(open.url)) await markTab(tabId, open.origin);
	const tab = await chrome.tabs.update(tabId, { url: open.url, active: true });
	if (open.placement === "new" && tab?.windowId !== undefined) {
		await chrome.windows.update(tab.windowId, { focused: true });
	}
}

/** Finds the tab to open in: the active one of the window in front, or a new empty one. */
async function findTabToOpenIn(placement: Placement): Promise<number> {
	if (placement === "active") {
		const activeTab = (await chrome.tabs.query({ active: true, lastFocusedWindow: true })).at(0);
		if (activeTab?.id !== undefined) return activeTab.id;
	}
	const newTab = await chrome.tabs.create({ active: true });
	if (newTab.id === undefined) throw new Error("Chrome made no tab to open the page in.");
	return newTab.id;
}
