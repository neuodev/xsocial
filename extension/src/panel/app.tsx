import { Logo } from "@xsocial/ui";

import { CHANNELS, channelFor } from "@/channel";
import { isPeopleSearch } from "@/linkedin";
import { Profile } from "@/panel/profile";
import { Search } from "@/panel/search";
import { useActiveTab } from "@/panel/tab";

// The side panel: the Xsocial header, then what the current tab offers to add.
export function App() {
	return (
		<div className="flex min-h-screen flex-col">
			<header className="flex items-center gap-2 border-b border-hairline px-4 py-3">
				<Logo />
				<DevLabel />
			</header>
			<main className="flex-1 p-4">
				<Current />
			</main>
		</div>
	);
}

// "Dev" beside the logo in the dev copy of the extension (channel.ts), so its panel is never
// mistaken for the installed one's when both are in Chrome.
function DevLabel() {
	if (channelFor(import.meta.env.MODE) !== CHANNELS.dev) return null;
	return (
		<span className="rounded-full border border-hairline px-2 text-eyebrow text-mute">Dev</span>
	);
}

// What the panel shows for the page beside it, once the tab has been read: the people of a
// people search to add in bulk, else where the tab's profile stands.
function Current() {
	const tab = useActiveTab();
	if (!tab) return null;
	// Keyed by address, so a new search or the next page of results starts with nothing picked.
	if (isPeopleSearch(tab.url) && tab.id !== undefined) {
		return <Search key={tab.url} tabId={tab.id} />;
	}
	return <Profile tab={tab} />;
}
