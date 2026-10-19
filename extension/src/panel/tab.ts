import { useEffect, useState } from "react";

// The tab the panel sits beside: the active tab of the panel's window. The extension may read any
// site (its host permissions, for "@page" in a message to the agent), so Chrome gives the URL and
// title of every tab but its own pages' (chrome://…), where both are undefined. `id` is Chrome's,
// for reading the page (snapshot.ts, page.ts); undefined only when the window has no tab.
export type Tab = { id: number | undefined; url: string | undefined; title: string | undefined };

export async function activeTab(): Promise<Tab> {
	const tab = (await chrome.tabs.query({ active: true, currentWindow: true })).at(0);
	return { id: tab?.id, url: tab?.url, title: tab?.title };
}

// The active tab, kept current as you switch tabs or the tab navigates (LinkedIn moves between
// profiles without reloading, which changes the URL and the title). Null until first read.
export function useActiveTab(): Tab | null {
	const [tab, setTab] = useState<Tab | null>(null);

	useEffect(() => {
		let current = true;
		const refresh = () => {
			void activeTab().then((next) => {
				if (current) setTab(next);
			});
		};
		const onUpdated = (
			_id: number,
			change: chrome.tabs.OnUpdatedInfo,
			updated: chrome.tabs.Tab,
		) => {
			if (!updated.active) return;
			if (change.url === undefined && change.title === undefined) return;
			refresh();
		};
		refresh();
		chrome.tabs.onActivated.addListener(refresh);
		chrome.tabs.onUpdated.addListener(onUpdated);
		return () => {
			current = false;
			chrome.tabs.onActivated.removeListener(refresh);
			chrome.tabs.onUpdated.removeListener(onUpdated);
		};
	}, []);

	return tab;
}
