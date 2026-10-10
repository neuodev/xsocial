import { Logo } from "@xsocial/ui";

import { isPeopleSearch } from "@/linkedin";
import { Profile } from "@/panel/profile";
import { Search } from "@/panel/search";
import { useActiveTab } from "@/panel/tab";

// The side panel: the Xsocial header, then what the current tab offers to add.
export function App() {
	return (
		<div className="flex min-h-screen flex-col">
			<header className="border-b border-hairline px-4 py-3">
				<Logo />
			</header>
			<main className="flex-1 p-4">
				<Current />
			</main>
		</div>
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
