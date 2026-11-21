import {
	AgentContext,
	AgentPanel,
	type AgentState,
	Chip,
	CLOSED,
	IconButton,
	Logo,
	Toasts,
	useAsk,
} from "@xsocial/ui";
import { Settings as Gear } from "lucide-react";
import { useState } from "react";

import { personId } from "@/apollo";
import { CHANNELS, channelFor } from "@/channel";
import { companyUrl, isNotifications, isPeopleSearch, isProfileViews } from "@/linkedin";
import { SOURCE } from "@/panel/agent/source";
import { Apollo } from "@/panel/apollo";
import { Notifications } from "@/panel/notifications";
import { Profile } from "@/panel/profile";
import { Search } from "@/panel/search";
import { Settings } from "@/panel/settings";
import { useActiveTab } from "@/panel/tab";
import { Viewers } from "@/panel/viewers";
import { CompanyView } from "@/panel/views/company";
import { Review } from "@/panel/views/review/list";
import { useWaiting } from "@/panel/views/review/load";

// The panel's views: what the page beside it offers to add, the activities waiting for the
// user's review, and the extension's settings (the gear in the header).
const VIEWS = ["page", "review", "settings"] as const;
type View = (typeof VIEWS)[number];

// The views the nav chips switch between, in their order; settings has the gear instead.
const TABS: { view: View; label: string }[] = [
	{ view: "page", label: "This page" },
	{ view: "review", label: "To review" },
];

// The side panel: the Xsocial header, then the view picked. The header is one thin bar,
// Linear-style: the mark, "Dev" in the dev copy, the views as small chips, the gear at its end.
//
//   ✕social  Dev   [This page]  To review 3                                  ⚙
//
// "To review" counts what waits for review (`useWaiting`), nothing when none does.
//
// It opens on the page beside it, as it always did; the gear opens the settings and closes them
// again. The Xsocial agent is
// within reach over every view, as in the desktop window: "↖ Agent", in a 36px strip pinned to
// the panel's foot under the view, opens the same chats, and any view can open it on a draft
// (`useAgent`), as a review card's "Revise with Xsocial" does. The strip takes its own room, so
// it never hides the end of the view.
export function App() {
	const [view, setView] = useState<View>("page");
	const [agent, setAgent] = useState<AgentState>(CLOSED);
	const ask = useAsk(setAgent);
	const waiting = useWaiting();
	return (
		<AgentContext.Provider value={ask}>
			<div className="flex min-h-screen flex-col">
				<header className="flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-hairline px-4 py-2">
					<Logo />
					<DevLabel />
					<nav aria-label="Views" className="ms-2 flex items-center gap-1">
						{TABS.map((tab) => (
							<Chip
								key={tab.view}
								label={tab.label}
								count={countOf(tab.view, waiting)}
								active={tab.view === view}
								onClick={() => setView(tab.view)}
							/>
						))}
					</nav>
					<IconButton
						label="Settings"
						icon={<Gear className="size-4" aria-hidden="true" />}
						aria-pressed={view === "settings"}
						onClick={() => setView(view === "settings" ? "page" : "settings")}
						className="ms-auto"
					/>
				</header>
				<main className="flex-1 p-4">
					<Body view={view} closeSettings={() => setView("page")} />
				</main>
				<footer className="sticky bottom-0 flex h-9 shrink-0 items-center justify-end border-hairline border-t bg-canvas px-2">
					<AgentPanel source={SOURCE} state={agent} onChange={setAgent} />
				</footer>
				<Toasts />
			</div>
		</AgentContext.Provider>
	);
}

// A view tab's count: what waits for review on "To review"; none on the others.
function countOf(view: View, waiting: number | null): number | null {
	if (view === "review") return waiting;
	return null;
}

function Body({ view, closeSettings }: { view: View; closeSettings: () => void }) {
	if (view === "settings") return <Settings close={closeSettings} />;
	if (view === "review") return <Review />;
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
// LinkedIn people search to add in bulk, the leads' activities LinkedIn's notifications answer
// the user's comments on, the leads among the viewers of the user's profile, the person of an
// Apollo page, the company of a LinkedIn company page (or any of its subpages), else where the
// tab's LinkedIn profile stands.
function Current() {
	const tab = useActiveTab();
	if (!tab) return null;
	if (tab.id === undefined) return <Profile tab={tab} />;
	// Keyed by company, so its subpages (People, Posts) keep what was read of it.
	const company = companyUrl(tab.url);
	if (company !== null) return <CompanyView key={company} page={company} />;
	// Keyed by address, so a new search or the next page of results starts with nothing picked,
	// and another Apollo person is read afresh.
	if (isPeopleSearch(tab.url)) return <Search key={tab.url} tabId={tab.id} />;
	// Keyed by tab only: each page follows its own notifications or viewers as they change.
	if (isNotifications(tab.url)) return <Notifications key={tab.id} tabId={tab.id} />;
	if (isProfileViews(tab.url)) return <Viewers key={tab.id} tabId={tab.id} />;
	if (personId(tab.url)) return <Apollo key={tab.url} tabId={tab.id} />;
	return <Profile tab={tab} />;
}
