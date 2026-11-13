import { safe } from "@xsocial/common";
import {
	isMac,
	isShortcut,
	Palette,
	type PaletteAsk,
	type PaletteItem,
	type PaletteSection,
	useLatest,
} from "@xsocial/ui";
import {
	Compass,
	FilePen,
	Lightbulb,
	type LucideIcon,
	RadioTower,
	Settings,
	UserRound,
	Users,
} from "lucide-react";
import { useEffect, useState } from "react";
import { z } from "zod";

import { api, toastFailure } from "@/api";
import type { Tab } from "@/components/navigation";
import { PageIcon, TabIcon } from "@/components/sidebar";
import { found, PLACES, type Place } from "@/components/spotlight/places";
import {
	opensOf,
	type Recent,
	RecentSchema,
	recentAfter,
	recentOfPlace,
} from "@/components/spotlight/recents";
import {
	grouped,
	isThing,
	pageOfThing,
	SCOPES,
	type Scope,
	type Thing,
	type ThingKind,
	typedOf,
} from "@/components/spotlight/things";
import { useRemembered } from "@/hooks/remembered";
import { postPageOf, request } from "@/showing";

// Whether this computer is a Mac, for the shortcut.
const MAC = isMac(navigator.userAgent);

// How long typing rests before it is searched, in milliseconds: a word typed fast is searched
// once, not a letter at a time.
const SETTLE_MS = 150;

// How many pages it offers beside the things found once something is typed.
const MOST_PAGES = 5;

// The spotlight, Cloudflare's: ⌘K (Ctrl+K off a Mac) from anywhere in the window, typing in a
// field included, opens a search over all of Xsocial (@xsocial/ui's `Palette`) to go anywhere at
// once; pressed again, it closes.
//
// Typed nothing, it offers what was last opened from it, pages and things alike (recents.ts),
// the search tips, then every screen and page. Typed something, the pages holding it (places.ts)
// and the things that do, by kind, as the agent's "@" finds them (things.ts): leads, ideas,
// posts, channels, members, settings, the strategy. A tip, or a kind's name and a colon typed
// ("leads: jane"), searches that kind alone.
//
// Picking a page opens it, as the sidebar does; a thing opens where it lives: an idea's page, a
// post's page, a lead's profile (showing.ts), the page holding anything else. Tab hands what is
// typed to the agent, as a draft to send.
//
//   ┌──────────────────────────────────────────────────────────────┐
//   │ 🔍 jane                                                [Esc] │
//   │ Pages                                                        │
//   │ Leads                                                        │
//   │ 👤 Jane Doe — Founder at Acme                             →  │
//   │ Members                                                      │
//   │ 👥 jane@acme.com — admin                                     │
//   │ [↑] [↓] to navigate  [↵] to select        Ask Xsocial [Tab]  │
//   └──────────────────────────────────────────────────────────────┘
export function Spotlight({
	onGo,
	onAsk,
}: {
	// Opens a screen on `page` (its first for null), and that page on `view` (its last for null).
	onGo: (screen: Tab, page: string | null, view: string | null) => void;
	onAsk: (draft: string) => void;
}) {
	const [open, setOpen] = useState(false);
	const [query, setQuery] = useState("");
	const [recents, setRecents] = useRemembered("spotlight", z.array(RecentSchema), []);
	const typed = typedOf(query);
	const { things, searching } = useThings(open, typed.scope, typed.words);
	const offers = offersOf(query, recents, things);
	useShortcut(() => setOpen(!open));

	// Closed, it starts afresh the next time: nothing typed.
	function close() {
		setOpen(false);
		setQuery("");
	}

	function pick(item: PaletteItem) {
		const target = offers.find((offer) => offer.item.id === item.id)?.target;
		if (target === undefined) return;
		// A tip searches its kind alone, the palette staying open for the words.
		if (target.kind === "tip") return setQuery(`${target.scope.prefix}: `);
		if (target.kind === "place") {
			setRecents(recentAfter(recents, recentOfPlace(target.place)));
			onGo(target.place.tab, target.place.page, target.place.view);
		} else {
			setRecents(recentAfter(recents, target.thing));
			openThing(target.thing, onGo);
		}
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
			placeholder="Search pages, leads, ideas, posts…"
			sections={sectionsOf(offers)}
			onPick={pick}
			ask={ask}
			empty={searching ? "Searching for" : "Nothing found for"}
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

// The things holding `words`, of `scope`'s kind alone or of every kind, searched once typing
// rests (SETTLE_MS), while the spotlight is open; nothing to search for nothing typed in no kind.
// What was found last stays shown while the next is searched, so the list doesn't blink with
// each letter; one the API couldn't answer finds nothing.
function useThings(
	open: boolean,
	scope: Scope | null,
	words: string,
): { things: Thing[]; searching: boolean } {
	const kind = scope?.kind ?? null;
	const wanted = open && (kind !== null || words !== "") ? `${kind}|${words}` : null;
	const [found, setFound] = useState<{ for: string; things: Thing[] } | null>(null);
	useEffect(() => {
		if (wanted === null) return;
		let current = true;
		const settled = setTimeout(async () => {
			const page = await safe(() => api.searchReferences({ query: words, kind, from: null }));
			if (!current) return;
			const things = page.errored() ? [] : page.unwrap().found.filter(isThing);
			setFound({ for: wanted, things });
		}, SETTLE_MS);
		return () => {
			current = false;
			clearTimeout(settled);
		};
	}, [wanted, kind, words]);
	if (wanted === null) return { things: [], searching: false };
	return { things: found?.things ?? [], searching: found?.for !== wanted };
}

// What picking an offer does: search a kind alone (a tip), open a page, or open a thing.
type Target =
	| { kind: "tip"; scope: Scope }
	| { kind: "place"; place: Place }
	| { kind: "thing"; thing: Thing };

// One thing offered: its group, the palette's item for it, and what picking it does.
type Offer = { group: string; item: PaletteItem; target: Target };

// What it offers for what is typed, in order. Typed nothing: the recents, the search tips, every
// page. Typed words alone: the first pages holding them, then the things found, by kind. A kind
// and a colon: that kind's things alone. Each item's id is its group's and its own
// ("recent:lead:l1", "page:content/ideas"), so one offered in two groups is told apart.
function offersOf(query: string, recents: readonly Recent[], things: readonly Thing[]): Offer[] {
	const typed = typedOf(query);
	if (typed.scope === null && typed.words === "") {
		return [
			...recents.flatMap((recent) => recentOffers(recent)),
			...SCOPES.map(tipOffer),
			...PLACES.map((place) => placeOffer(place, "Pages", "page")),
		];
	}
	const kinds = grouped([...things]).flatMap(({ scope, things: ofKind }) =>
		ofKind.map((thing) => thingOffer(thing, scope.group, "found")),
	);
	return [...pageOffers(typed.scope, typed.words), ...kinds];
}

// The first pages holding the words typed, MOST_PAGES at most; none while one kind is searched.
function pageOffers(scope: Scope | null, words: string): Offer[] {
	if (scope !== null) return [];
	return found(PLACES, words)
		.slice(0, MOST_PAGES)
		.map((place) => placeOffer(place, "Pages", "page"));
}

// A recent as offered, in Recents: its page as it is now, or the thing as it was found; none for
// one no longer offered (recents.ts, `opensOf`).
function recentOffers(recent: Recent): Offer[] {
	const opens = opensOf(recent);
	if (opens === null) return [];
	if (opens.kind === "place") return [placeOffer(opens.place, "Recents", "recent")];
	return [thingOffer(opens.thing, "Recents", "recent")];
}

// A search tip, Cloudflare's: "leads: — Search leads", picked to search leads alone.
function tipOffer(scope: Scope): Offer {
	const Icon = KIND_ICONS[scope.kind];
	return {
		group: "Search tips",
		item: {
			id: `tip:${scope.prefix}`,
			title: `${scope.prefix}:`,
			detail: scope.tip,
			icon: <Icon className="size-4" />,
		},
		target: { kind: "tip", scope },
	};
}

// A page as offered: its icon as the sidebar shows it, its name, its screen after a dash.
function placeOffer(place: Place, group: string, prefix: string): Offer {
	return {
		group,
		item: {
			id: `${prefix}:${place.id}`,
			title: place.title,
			detail: place.detail,
			icon: <PlaceIcon place={place} />,
		},
		target: { kind: "place", place },
	};
}

// A thing as offered: its kind's icon, its title, and the line saying more after a dash.
function thingOffer(thing: Thing, group: string, prefix: string): Offer {
	const Icon = KIND_ICONS[thing.kind];
	return {
		group,
		item: {
			id: `${prefix}:${thing.kind}:${thing.id}`,
			title: thing.title,
			detail: thing.detail,
			icon: <Icon className="size-4" />,
		},
		target: { kind: "thing", thing },
	};
}

// The offers as the palette's groups, each group where its first offer is.
function sectionsOf(offers: readonly Offer[]): PaletteSection[] {
	const titles = [...new Set(offers.map((offer) => offer.group))];
	return titles.map((title) => ({
		title,
		items: offers.filter((offer) => offer.group === title).map((offer) => offer.item),
	}));
}

// Each kind's icon, as the sidebar's pages draw them where it has one (an idea's bulb, a
// channel's tower, the strategy's compass).
const KIND_ICONS: Record<ThingKind, LucideIcon> = {
	lead: UserRound,
	idea: Lightbulb,
	publication: FilePen,
	channel: RadioTower,
	member: Users,
	setting: Settings,
	strategy: Compass,
};

// Opens a thing where it lives: an idea's page in Content, a lead's profile, a post's page
// where it stands (read first, for its status; why it couldn't be, as a toast); anything else,
// the page that holds it (things.ts, `pageOfThing`).
function openThing(
	thing: Thing,
	onGo: (screen: Tab, page: string | null, view: string | null) => void,
) {
	if (thing.kind === "idea") return request({ kind: "idea", id: thing.id, page: "ideas" });
	if (thing.kind === "lead") return request({ kind: "lead", id: thing.id, page: "leads" });
	if (thing.kind === "publication") {
		/** Reads the post for its status, then opens it on the page where it stands. */
		async function openPublication() {
			const post = await api.publication(thing.id);
			request({ kind: "publication", id: thing.id, page: postPageOf(post.status) });
		}
		toastFailure(openPublication());
		return;
	}
	const page = pageOfThing(thing);
	onGo(page.tab, page.page, null);
}

// A place's icon, as the sidebar shows it: a view's, else a page's, else its screen's.
function PlaceIcon({ place }: { place: Place }) {
	if (place.view !== null) return <PageIcon page={place.view} />;
	if (place.page !== null) return <PageIcon page={place.page} />;
	return <TabIcon tab={place.tab} />;
}
