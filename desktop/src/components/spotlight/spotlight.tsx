import {
	isMac,
	isShortcut,
	Palette,
	type PaletteAsk,
	type PaletteItem,
	type PaletteSection,
	useLatest,
} from "@xsocial/ui";
import { useEffect, useState } from "react";
import { z } from "zod";

import type { Tab } from "@/components/navigation";
import { PageIcon, TabIcon } from "@/components/sidebar";
import {
	found,
	PLACES,
	type Place,
	recentAfter,
	recentPlaces,
} from "@/components/spotlight/places";
import { useRemembered } from "@/hooks/remembered";

// Whether this computer is a Mac, for the shortcut.
const MAC = isMac(navigator.userAgent);

// The spotlight, Cloudflare's: ⌘K (Ctrl+K off a Mac) from anywhere in the window, typing in a
// field included, opens a search over Xsocial (@xsocial/ui's `Palette`) to go anywhere at once;
// pressed again, it closes. Typed nothing, it offers the places last opened from it (remembered
// across launches), then every screen and page; typing narrows them (places.ts). Picking one
// opens it, as the sidebar does; Tab hands what is typed to the agent, as a draft to send.
//
//   ┌──────────────────────────────────────────────────────────────┐
//   │ 🔍 Search pages…                                       [Esc] │
//   │ Recents                                                      │
//   │ 💡 Ideas — Content                                        →  │
//   │ Pages                                                        │
//   │ ↖ Agent                                                      │
//   │ ▣ Activity                                                   │
//   │ ☑ To review — Activity                                       │
//   │ [↑] [↓] to navigate  [↵] to select        Ask Xsocial [Tab]  │
//   └──────────────────────────────────────────────────────────────┘
export function Spotlight({
	onGo,
	onAsk,
}: {
	onGo: (screen: Tab, page: string | null) => void;
	onAsk: (draft: string) => void;
}) {
	const [open, setOpen] = useState(false);
	const [query, setQuery] = useState("");
	const [recents, setRecents] = useRemembered("spotlight-recents", z.array(z.string()), []);
	useShortcut(() => setOpen(!open));

	// Closed, it starts afresh the next time: nothing typed.
	function close() {
		setOpen(false);
		setQuery("");
	}

	function pick(item: PaletteItem) {
		const place = placeOf(item.id);
		if (place === null) return;
		setRecents(recentAfter(recents, place.id));
		onGo(place.tab, place.page);
		close();
	}

	const ask: PaletteAsk = {
		label: "Ask Xsocial",
		onAsk: () => {
			onAsk(query.trim());
			close();
		},
	};

	return (
		<Palette
			open={open}
			onOpenChange={(next) => {
				if (next) return setOpen(true);
				close();
			}}
			query={query}
			onQuery={setQuery}
			placeholder="Search pages…"
			sections={sectionsOf(query, recents)}
			onPick={pick}
			ask={ask}
			empty="Nothing found for"
		/>
	);
}

// Calls `onPress` on ⌘K (Ctrl+K off a Mac) wherever the focus is, and keeps the browser from
// doing its own with it. Listened for once; the latest `onPress` is the one called.
function useShortcut(onPress: () => void) {
	const latest = useLatest(onPress);
	useEffect(() => {
		function keys(event: KeyboardEvent) {
			if (!isShortcut(event, MAC, "k")) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [latest]);
}

// What it offers for what is typed: typed nothing, the recent places, then every place; typed
// something, the places found for it. A place shows in both groups by an id of each
// ("recent:leads", "page:leads"), so the highlight tells them apart.
function sectionsOf(query: string, recents: readonly string[]): PaletteSection[] {
	if (query.trim() === "") {
		return [
			{ title: "Recents", items: recentPlaces(recents).map((place) => itemOf(place, "recent")) },
			{ title: "Pages", items: PLACES.map((place) => itemOf(place, "page")) },
		];
	}
	return [{ title: "Pages", items: found(PLACES, query).map((place) => itemOf(place, "page")) }];
}

// A place as the palette lists it, in its group: its icon, its name, its screen after a dash.
function itemOf(place: Place, group: "recent" | "page"): PaletteItem {
	return {
		id: `${group}:${place.id}`,
		title: place.title,
		detail: place.detail,
		icon: <PlaceIcon place={place} />,
	};
}

// The place a palette item opens, by its id after its group's: "page:content/ideas" → Ideas.
function placeOf(itemId: string): Place | null {
	const id = itemId.slice(itemId.indexOf(":") + 1);
	return PLACES.find((place) => place.id === id) ?? null;
}

// A place's icon, as the sidebar shows it: a page's, else its screen's.
function PlaceIcon({ place }: { place: Place }) {
	if (place.page !== null) return <PageIcon page={place.page} />;
	return <TabIcon tab={place.tab} />;
}
