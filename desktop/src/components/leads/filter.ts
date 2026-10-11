import type { Lead } from "@/api";
import { leadLabel } from "@/format";

// The rules behind the Leads screen's search and selection, kept apart from React so they are
// tested on their own (filter.test.ts).

// Whether a lead matches what was typed in the search: every word of it, in any order and any
// case, somewhere in their name (or slug, until a scrape names them), their profile's address,
// their headline or their location. Nothing typed matches everyone.
//
//   Jane Doe, https://www.linkedin.com/in/jane-doe-42, "Recruiter at Acme", "Cairo, Egypt"
//     ""               → true
//     "jane"           → true
//     "DOE jane"       → true   (any order, any case)
//     "doe-42"         → true   (the address)
//     "recruiter cairo"→ true   (the headline and the location)
//     "jane smith"     → false  (every word must match)
export function matches(lead: Lead, query: string): boolean {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	const known = [leadLabel(lead), lead.linkedinUrl, lead.headline, lead.location];
	const text = known
		.filter((part) => part !== null)
		.join(" ")
		.toLowerCase();
	return words.every((word) => text.includes(word));
}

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
