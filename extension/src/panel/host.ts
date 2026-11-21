import { onEngaged, onLeadAdded } from "@/messages";
import { blocked, desktop } from "@/panel/connection";
import type { PanelHost } from "@/panel/views/host";

/**
 * How often the panel's lists and counts are read again while open, in milliseconds:
 * 30 × 1,000 = 30 s. The app writes proposals after each run (8am and 1pm), and the user may act
 * from the desktop window or Claude, none of which the panel hears of.
 */
const REFRESH_EVERY_MS = 30 * 1000;

/**
 * The side panel's host (views/host.ts's `PanelHost`): the app over MCP by native messaging,
 * reconnecting after it quit; a page opened in the tab beside the panel; what the panel shows
 * read again every REFRESH_EVERY_MS and as soon as the service worker records something the user
 * made by hand (record.ts), or adds a lead on its own (auto-add, visit.ts).
 */
export const EXTENSION_HOST: PanelHost = {
	client: desktop,
	blocked,
	open: (url) => void openBesidePanel(url),
	onChanged: (listener) => {
		const timer = setInterval(listener, REFRESH_EVERY_MS);
		const stop = onEngaged(listener);
		return () => {
			clearInterval(timer);
			stop();
		};
	},
	onLeadAdded,
};

/** Opens `url` in the window's active tab, beside the panel; in a new tab when it has none. */
async function openBesidePanel(url: string): Promise<void> {
	const tab = (await chrome.tabs.query({ active: true, currentWindow: true })).at(0);
	if (tab?.id === undefined) {
		await chrome.tabs.create({ url });
		return;
	}
	await chrome.tabs.update(tab.id, { url });
}
