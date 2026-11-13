import { pagesOf, TAB_LABELS, TABS, type Tab, viewsOf } from "@/components/navigation";

// Where the spotlight (spotlight.tsx) takes the window: every screen of the sidebar, every page
// of a screen made of pages, and every view of a page made of views (its tabs), named as the
// sidebar and the tabs name them, each with what it is in after it. Pure, so what it finds is
// tested without a window.

// A place: its screen, its page (none for the screen itself, which opens on its first page), its
// view (none for a page, which opens on its view last open), its name, and what it is in. Its id
// is its path: "leads", "content/ideas", "leads/activities/review".
export type Place = {
	id: string;
	tab: Tab;
	page: string | null;
	view: string | null;
	title: string;
	detail: string | null;
};

// Every place, in the sidebar's order: each screen, then its pages, each with its views.
//
//   Agent; Leads; Activities — Leads; To review — Activities; Writing — Activities; …; Content, …
export const PLACES: Place[] = TABS.flatMap((tab) => [
	{ id: tab, tab, page: null, view: null, title: TAB_LABELS[tab], detail: null },
	...pagesOf(tab).flatMap(({ page, label }) => [
		{ id: `${tab}/${page}`, tab, page, view: null, title: label, detail: TAB_LABELS[tab] },
		...viewsOf(page).map((each) => ({
			id: `${tab}/${page}/${each.view}`,
			tab,
			page,
			view: each.view,
			title: each.label,
			detail: label,
		})),
	]),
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
