import type { LeadId, UserId } from "@xsocial/common";

import type { Lead } from "@/api";

// The rules behind the Leads screen's selection, kept apart from React so they are tested on
// their own (filter.test.ts). The leads "shown" are those loaded so far: the search runs on the
// native side (src-tauri/src/search.rs), and further pages load as the list scrolls (pages.ts).

// The selection with one lead flipped: added when it was not in it, taken out when it was.
//
//   toggled({a}, "b") → {a, b}
//   toggled({a}, "a") → {}
export function toggled(selected: ReadonlySet<LeadId>, id: LeadId): ReadonlySet<LeadId> {
	if (selected.has(id)) return new Set([...selected].filter((other) => other !== id));
	return new Set([...selected, id]);
}

// The selected leads among those shown. A lead picked before the search hid it stays picked but
// is neither counted nor removed, so a search never removes someone out of sight.
//
//   shown [a, b], selected {b, c} → [b]
export function pickedAmong(shown: Lead[], selected: ReadonlySet<LeadId>): Lead[] {
	return shown.filter((lead) => selected.has(lead.id));
}

// What the list's moves changed while the server answers, applied over the leads loaded until
// they load again: the leads gone (archived, unarchived or deleted) and the owners given.
export type Changes = { gone: ReadonlySet<LeadId>; given: ReadonlyMap<LeadId, UserId> };

// One move, as it shows at once: leads gone from the tab, or given to `owner`.
export type Change =
	| { kind: "gone"; ids: LeadId[] }
	| { kind: "given"; ids: LeadId[]; owner: UserId };

export const UNCHANGED: Changes = { gone: new Set(), given: new Map() };

// `changes` with one more move, the later winning for a lead given twice.
//
//   {} + gone [a]          → gone {a}
//   {} + given [a, b] omar → given {a: omar, b: omar}
export function changed(changes: Changes, change: Change): Changes {
	if (change.kind === "gone") {
		return { ...changes, gone: new Set([...changes.gone, ...change.ids]) };
	}
	const given = new Map(changes.given);
	for (const id of change.ids) given.set(id, change.owner);
	return { ...changes, given };
}

// The leads loaded as the moves made show them: those gone left out, those given with their new
// owner.
//
//   [a (omar), b (omar), c (omar)], gone {b}, given {c: jane} → [a (omar), c (jane)]
export function applied(leads: Lead[], changes: Changes): Lead[] {
	return leads
		.filter((lead) => !changes.gone.has(lead.id))
		.map((lead) => ownedAsGiven(lead, changes.given));
}

// `lead`, owned by whom it was given to, if it was.
function ownedAsGiven(lead: Lead, given: ReadonlyMap<LeadId, UserId>): Lead {
	const owner = given.get(lead.id);
	if (owner === undefined) return lead;
	return { ...lead, ownerId: owner };
}

// The selection after the "select all" box was clicked: every lead shown, or none of them when
// all were picked already. Leads picked but hidden by the search keep their state.
//
//   shown [a, b], selected {}        → {a, b}
//   shown [a, b], selected {a}       → {a, b}
//   shown [a, b], selected {a, b, c} → {c}
export function allToggled(shown: Lead[], selected: ReadonlySet<LeadId>): ReadonlySet<LeadId> {
	const ids = shown.map((lead) => lead.id);
	if (ids.every((id) => selected.has(id))) {
		return new Set([...selected].filter((id) => !ids.includes(id)));
	}
	return new Set([...selected, ...ids]);
}
