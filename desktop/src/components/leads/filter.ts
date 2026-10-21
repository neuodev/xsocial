import type { Lead } from "@/api";

// The rules behind the Leads screen's selection, kept apart from React so they are tested on
// their own (filter.test.ts). The leads "shown" are those loaded so far: the search runs on the
// native side (src-tauri/src/search.rs), and further pages load as the list scrolls (pages.ts).

// The selection with one lead flipped: added when it was not in it, taken out when it was.
//
//   toggled({a}, "b") → {a, b}
//   toggled({a}, "a") → {}
export function toggled(selected: ReadonlySet<string>, id: string): ReadonlySet<string> {
	if (selected.has(id)) return new Set([...selected].filter((other) => other !== id));
	return new Set([...selected, id]);
}

// The selected leads among those shown. A lead picked before the search hid it stays picked but
// is neither counted nor removed, so a search never removes someone out of sight.
//
//   shown [a, b], selected {b, c} → [b]
export function pickedAmong(shown: Lead[], selected: ReadonlySet<string>): Lead[] {
	return shown.filter((lead) => selected.has(lead.id));
}

// The selection after the "select all" box was clicked: every lead shown, or none of them when
// all were picked already. Leads picked but hidden by the search keep their state.
//
//   shown [a, b], selected {}        → {a, b}
//   shown [a, b], selected {a}       → {a, b}
//   shown [a, b], selected {a, b, c} → {c}
export function allToggled(shown: Lead[], selected: ReadonlySet<string>): ReadonlySet<string> {
	const ids = shown.map((lead) => lead.id);
	if (ids.every((id) => selected.has(id))) {
		return new Set([...selected].filter((id) => !ids.includes(id)));
	}
	return new Set([...selected, ...ids]);
}
