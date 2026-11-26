import type { LeadId, Mark, Stage, UserId } from "@xsocial/common";

import type { Lead } from "@/api";

// The rules behind the Leads screen's selection, kept apart from React so they are tested on
// their own (filter.test.ts). The leads "shown" are those loaded so far: the search runs on the
// native side (src-tauri/src/search.rs), and further pages load as the list scrolls (pages.ts).

/**
 * Toggles one lead in the selection: added when it was not in it, taken out when it was.
 *
 *   toggleLead({a}, "b") → {a, b}
 *   toggleLead({a}, "a") → {}
 */
export function toggleLead(selected: ReadonlySet<LeadId>, leadId: LeadId): ReadonlySet<LeadId> {
	if (selected.has(leadId)) return new Set([...selected].filter((other) => other !== leadId));
	return new Set([...selected, leadId]);
}

/**
 * Finds the selected leads among those shown. A lead picked before the search hid it stays
 * picked but is neither counted nor moved, so a search never moves someone out of sight.
 *
 *   shown [a, b], selected {b, c} → [b]
 */
export function findPicked(shown: Lead[], selected: ReadonlySet<LeadId>): Lead[] {
	return shown.filter((lead) => selected.has(lead.id));
}

/**
 * What the list's moves changed while the server answers, applied over the leads loaded until
 * they load again: the leads gone (archived, unarchived or deleted), the owners given, and the
 * marks set.
 */
export type Changes = {
	gone: ReadonlySet<LeadId>;
	ownerByLead: ReadonlyMap<LeadId, UserId>;
	markByLead: ReadonlyMap<LeadId, Mark>;
};

/** One move, as it shows at once: leads gone from the tab, given to `owner`, or marked. */
export type Change =
	| { kind: "gone"; ids: LeadId[] }
	| { kind: "given"; ids: LeadId[]; owner: UserId }
	| { kind: "marked"; ids: LeadId[]; mark: Mark };

export const UNCHANGED: Changes = {
	gone: new Set(),
	ownerByLead: new Map(),
	markByLead: new Map(),
};

/**
 * Adds one more move to `changes`, the later winning for a lead given or marked twice.
 *
 *   {} + gone [a]                → gone {a}
 *   {} + given [a, b] omar       → ownerByLead {a: omar, b: omar}
 *   {} + marked [a] converted    → markByLead {a: converted}
 */
export function addChange(changes: Changes, change: Change): Changes {
	if (change.kind === "gone") {
		return { ...changes, gone: new Set([...changes.gone, ...change.ids]) };
	}
	if (change.kind === "given") {
		const givenOwners = change.ids.map((id): [LeadId, UserId] => [id, change.owner]);
		return { ...changes, ownerByLead: new Map([...changes.ownerByLead, ...givenOwners]) };
	}
	const setMarks = change.ids.map((id): [LeadId, Mark] => [id, change.mark]);
	return { ...changes, markByLead: new Map([...changes.markByLead, ...setMarks]) };
}

/**
 * Applies the moves made to the leads loaded: those gone left out, those given with their new
 * owner, those marked in the stage the mark moves them to.
 *
 *   [a (omar), b (omar), c (omar)], gone {b}, ownerByLead {c: jane} → [a (omar), c (jane)]
 */
export function applyChanges(leads: Lead[], changes: Changes): Lead[] {
	return leads
		.filter((lead) => !changes.gone.has(lead.id))
		.map((lead) => setGivenOwner(lead, changes.ownerByLead))
		.map((lead) => setMarkedStage(lead, changes.markByLead));
}

/** Sets `lead`'s owner to whom it was given, if it was. */
function setGivenOwner(lead: Lead, ownerByLead: ReadonlyMap<LeadId, UserId>): Lead {
	const owner = ownerByLead.get(lead.id);
	if (owner === undefined) return lead;
	return { ...lead, ownerId: owner };
}

/** Sets `lead`'s stage to the one its mark moves it to (`predictMarkedStage`), if marked. */
function setMarkedStage(lead: Lead, markByLead: ReadonlyMap<LeadId, Mark>): Lead {
	const mark = markByLead.get(lead.id);
	if (mark === undefined) return lead;
	return { ...lead, stage: predictMarkedStage(lead.stage, mark) };
}

/**
 * Predicts the stage a mark moves a lead to, as the API's rule decides it (docs/warm.md, §2):
 * converted wins over every stage but abandoned; messaged counts only once connected.
 *
 * | stage     | mark      | stage after |
 * | --------- | --------- | ----------- |
 * | connected | messaged  | messaged    |
 * | warm      | messaged  | warm        |
 * | warm      | converted | converted   |
 * | abandoned | converted | abandoned   |
 */
export function predictMarkedStage(stage: Stage | null, mark: Mark): Stage | null {
	if (stage === "abandoned") return stage;
	if (mark === "converted") return "converted";
	if (stage === "connected") return "messaged";
	return stage;
}

/**
 * Toggles every lead shown after the "select all" box was clicked: every one picked, or none of
 * them when all were picked already. Leads picked but hidden by the search keep their state.
 *
 *   shown [a, b], selected {}        → {a, b}
 *   shown [a, b], selected {a}       → {a, b}
 *   shown [a, b], selected {a, b, c} → {c}
 */
export function toggleAll(shown: Lead[], selected: ReadonlySet<LeadId>): ReadonlySet<LeadId> {
	const shownIds = shown.map((lead) => lead.id);
	if (shownIds.every((id) => selected.has(id))) {
		return new Set([...selected].filter((id) => !shownIds.includes(id)));
	}
	return new Set([...selected, ...shownIds]);
}
