import { IconButton, Logo } from "@xsocial/ui";
import { Settings as Gear } from "lucide-react";
import { useState } from "react";

import { personId } from "@/apollo";
import { CHANNELS, channelFor } from "@/channel";
import { isPeopleSearch } from "@/linkedin";
import { Apollo } from "@/panel/apollo";
import { Profile } from "@/panel/profile";
import { Search } from "@/panel/search";
import { Settings } from "@/panel/settings";
import { useActiveTab } from "@/panel/tab";

// The side panel: the Xsocial header, then what the current tab offers to add, or the
// extension's settings while they are open (the gear in the header).
export function App() {
	const [settings, setSettings] = useState(false);
	return (
		<div className="flex min-h-screen flex-col">
			<header className="flex items-center gap-2 border-b border-hairline px-4 py-3">
				<Logo />
				<DevLabel />
				<IconButton
					label="Settings"
					icon={<Gear className="size-4" aria-hidden="true" />}
					onClick={() => setSettings((open) => !open)}
					className="ml-auto"
				/>
			</header>
			<main className="flex-1 p-4">
				<Body settings={settings} closeSettings={() => setSettings(false)} />
			</main>
		</div>
	);
}

function Body({ settings, closeSettings }: { settings: boolean; closeSettings: () => void }) {
	if (settings) return <Settings close={closeSettings} />;
	return <Current />;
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
// LinkedIn people search to add in bulk, the person of an Apollo page, else where the tab's
// LinkedIn profile stands.
function Current() {
	const tab = useActiveTab();
	if (!tab) return null;
	if (tab.id === undefined) return <Profile tab={tab} />;
	// Keyed by address, so a new search or the next page of results starts with nothing picked,
	// and another Apollo person is read afresh.
	if (isPeopleSearch(tab.url)) return <Search key={tab.url} tabId={tab.id} />;
	if (personId(tab.url)) return <Apollo key={tab.url} tabId={tab.id} />;
	return <Profile tab={tab} />;
}
