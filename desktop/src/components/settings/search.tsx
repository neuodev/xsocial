import { Search as SearchIcon } from "lucide-react";
import { createContext, useContext } from "react";

// What the user typed in the Settings search box, for every card on the screen to decide by
// itself whether it shows (card.tsx). Empty: every card shows.
export const SearchContext = createContext("");

export function useSearch(): string {
	return useContext(SearchContext);
}

// Whether a card's words match what was typed: every word typed appears somewhere in them, in
// any order, whatever the case. Nothing typed matches everything.
//
// | typed              | card's words                                 | matches |
// | ------------------ | -------------------------------------------- | ------- |
// | ``                 | anything                                     | yes     |
// | `apify`            | "Apify budget", "Each run asks Apify …"      | yes     |
// | `BUDGET apify`     | "Apify budget", …                            | yes     |
// | `repost`           | "Publishing on LinkedIn", …, "Repost on its own" | yes |
// | `dark mode`        | "Appearance", "Light, dark …", "theme"       | no, "mode" is not in them |
export function matches(query: string, words: string[]): boolean {
	const text = words.join(" ").toLowerCase();
	return query
		.toLowerCase()
		.split(/\s+/)
		.filter((word) => word !== "")
		.every((word) => text.includes(word));
}

// The box to search the settings in, at the top of the screen, with a magnifier inside it.
export function SearchBox({ query, onQuery }: { query: string; onQuery: (query: string) => void }) {
	return (
		<div className="relative">
			<SearchIcon
				aria-hidden="true"
				className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label="Search settings"
				placeholder="Search settings"
				value={query}
				onChange={(event) => onQuery(event.currentTarget.value)}
				className="h-9 w-full rounded-sm border border-hairline bg-canvas-elevated ps-9 pe-3 text-body-md text-ink outline-none placeholder:text-faint focus-visible:outline-2 focus-visible:outline-link"
			/>
		</div>
	);
}

// "No setting matches “xyz”.", shown only when every card hid itself: it is then the first
// child of the cards' list (`first:block`). Kept last in the list, so any card showing above it
// hides it.
export function NoMatch() {
	const query = useSearch();
	return (
		<p className="hidden py-8 text-center text-body-md text-mute first:block">
			No setting matches “{query.trim()}”.
		</p>
	);
}
