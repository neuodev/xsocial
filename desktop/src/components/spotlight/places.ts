import { pagesOf, TAB_LABELS, TABS, type Tab } from "@/components/navigation";

// Where the spotlight (spotlight.tsx) takes the window: every screen of the sidebar, and every
// page of a screen made of pages, named as the sidebar names them, a page with its screen after
// it. Pure, so what it finds is tested without a window.

// A place: its screen, its page (none for the screen itself, which opens on its page last open),
// its name, and the screen a page belongs to. Its id is its path: "leads", "content/ideas".
export type Place = {
	id: string;
	tab: Tab;
	page: string | null;
	title: string;
	detail: string | null;
};

// Every place, in the sidebar's order: each screen, then its pages.
//
//   Agent; Activity, To review — Activity, Writing — Activity, Feed — Activity; Schedules, …
export const PLACES: Place[] = TABS.flatMap((tab) => [
	{ id: tab, tab, page: null, title: TAB_LABELS[tab], detail: null },
	...pagesOf(tab).map(({ page, label }) => ({
		id: `${tab}/${page}`,
		tab,
		page,
		title: label,
		detail: TAB_LABELS[tab],
	})),
]);

// The places holding every word typed, in its name or its screen's, whatever their case: those
// whose name starts with the first word first, then those whose name holds it, then the rest
// (found by their screen), each group in the sidebar's order. Every place for nothing typed.
//
// | typed         | found                                                   |
// | ------------- | ------------------------------------------------------- |
// | ""            | every place                                             |
// | "ide"         | Ideas — Content                                         |
// | "content"     | Content, then its pages (named after it)                |
// | "set ai"      | AI — Settings                                           |
// | "pub"         | Published — Schedules, Published — Content, Publishing — Settings |
// | "zzz"         | none                                                    |
export function found(places: readonly Place[], typed: string): Place[] {
	const words = typed
		.toLowerCase()
		.split(/\s+/)
		.filter((word) => word !== "");
	const first = words.at(0);
	if (first === undefined) return [...places];
	return places
		.filter((place) => words.every((word) => textOf(place).includes(word)))
		.sort((one, other) => rankOf(one, first) - rankOf(other, first));
}

// What a place is searched by: its name and its screen's, in lower case.
function textOf(place: Place): string {
	return `${place.title} ${place.detail ?? ""}`.toLowerCase();
}

// How well a place's name answers a word: 0 when it starts with it, 1 when it holds it, 2 when
// only its screen does.
function rankOf(place: Place, word: string): number {
	const title = place.title.toLowerCase();
	if (title.startsWith(word)) return 0;
	if (title.includes(word)) return 1;
	return 2;
}

// The most places the spotlight remembers as recent.
export const MOST_RECENT = 5;

// The recent places after opening `id`: it first, the others after it as they were, at most
// MOST_RECENT.
//
//   ["leads", "content/ideas"], "content/refs"  → ["content/refs", "leads", "content/ideas"]
//   ["leads", "content/ideas"], "content/ideas" → ["content/ideas", "leads"]
export function recentAfter(recents: readonly string[], id: string): string[] {
	return [id, ...recents.filter((each) => each !== id)].slice(0, MOST_RECENT);
}

// The places of the ids kept as recent, in their order; one no longer a place (a page since
// removed) left out.
export function recentPlaces(recents: readonly string[]): Place[] {
	return recents.flatMap((id) => PLACES.filter((place) => place.id === id));
}
