import type { ReactNode } from "react";

// The rules behind Linear's filters (filter.tsx), kept apart from React so they are tested on
// their own (narrowing.test.ts): what a filter holds, whether it narrows a list, what it shows
// as chosen, and what picking, clearing and typing do.

/**
 * One way a list is narrowed (a tier, a level, a tag): its name and icon, and its choices with
 * their counts; then either of two kinds:
 *
 * - one choice (`OneOf`): the one chosen (`value`), the one meaning "not narrowed" (`all`), and
 *   what picking another does: "Status is Active".
 * - several (`AnyOf`, `multiple`): the choices ticked (`values`), none meaning "not narrowed",
 *   and what ticking or unticking one does: "Lead tag is any of Champion, Buyer".
 */
export type FilterGroup = OneOf | AnyOf;

/** What every filter has: its name, its icon and its choices. */
type Named = { label: string; icon: ReactNode; options: readonly FilterOption[] };

/** A filter of one choice, `all` among its options. */
export type OneOf = Named & {
	multiple?: false;
	value: string;
	all: string;
	onChange: (value: string) => void;
};

/** A filter of any number of choices, ticked at once; none ticked narrows nothing. */
export type AnyOf = Named & {
	multiple: true;
	values: readonly string[];
	onChange: (values: string[]) => void;
};

/** One choice: what it is, its name, and how many it keeps (null when not counted). */
export type FilterOption = { value: string; label: string; count: number | null };

/** The most choices a filter names, in its menu row and its chip, before it says how many. */
const MAX_NAMED_CHOICES = 2;

/**
 * Whether `group` narrows its list: a choice other than its `all`, or any choice ticked.
 *
 *   Status at "active" → true; Status at "all" → false
 *   Lead tag ticking [champion] → true; Lead tag ticking [] → false
 */
export function isNarrowed(group: FilterGroup): boolean {
	if (group.multiple) return group.values.length > 0;
	return group.value !== group.all;
}

/**
 * Finds the choices `group` narrows by, in its options' order: the one chosen, or those ticked;
 * none while it narrows nothing.
 *
 *   Status at "active" → [Active]; Lead tag ticking [buyer, champion] → [Champion, Buyer]
 */
export function findChosenOptions(group: FilterGroup): FilterOption[] {
	if (!isNarrowed(group)) return [];
	return group.options.filter((option) => isChosen(group, option.value));
}

/** Whether the choice `value` is the one chosen in `group`, or one of those ticked. */
function isChosen(group: FilterGroup, value: string): boolean {
	if (group.multiple) return group.values.includes(value);
	return group.value === value;
}

/**
 * Writes what `group` narrows by, as its row in the menu and its chip show it, Linear's: the
 * names of up to two choices, else how many of the filter's kind; "" while it narrows nothing.
 *
 *   Status at "active" → "Active"; Lead tag ticking [champion, buyer] → "Champion, Buyer"
 *   Stage ticking 8 stages → "8 stages"; Status ticking 3 → "3 statuses"
 */
export function writeAppliedLabel(group: FilterGroup): string {
	const chosenOptions = findChosenOptions(group);
	if (chosenOptions.length <= MAX_NAMED_CHOICES) {
		return chosenOptions.map((option) => option.label).join(", ");
	}
	return `${chosenOptions.length} ${pluralizeLabel(group.label)}`;
}

/**
 * Pluralizes a filter's name, lower-cased, as a count says it: "Stage" → "stages", "Lead tag" →
 * "lead tags", "Status" → "statuses".
 */
function pluralizeLabel(label: string): string {
	const lowerLabel = label.toLowerCase();
	if (lowerLabel.endsWith("s")) return `${lowerLabel}es`;
	return `${lowerLabel}s`;
}

/**
 * Writes how a chip reads between its filter's name and its choices: "is" for one, "is any of"
 * for several, as Linear's.
 *
 *   [Active] → "is"; [Champion] → "is"; [Champion, Buyer] → "is any of"
 */
export function writeChipVerb(group: FilterGroup): string {
	if (findChosenOptions(group).length > 1) return "is any of";
	return "is";
}

/**
 * Picks the choice `value` in `group`: chosen in place of the other in a filter of one choice
 * (nothing when it is chosen already); ticked, or unticked when it was, in a filter of several.
 *
 *   Status at "all", pick "active" → onChange("active")
 *   Lead tag ticking [champion], pick "buyer" → onChange([champion, buyer])
 *   Lead tag ticking [champion, buyer], pick "champion" → onChange([buyer])
 */
export function pickChoice(group: FilterGroup, value: string) {
	if (group.multiple) return group.onChange(toggleValue(group.values, value));
	if (value !== group.value) group.onChange(value);
}

/**
 * Toggles `value` among `values`: added when it was not among them, taken out when it was.
 *
 *   [a], b → [a, b]; [a, b], a → [b]
 */
export function toggleValue(values: readonly string[], value: string): string[] {
	if (values.includes(value)) return values.filter((other) => other !== value);
	return [...values, value];
}

/** Clears `group`: back to its `all`, or nothing ticked; nothing when it narrows nothing. */
export function clearFilter(group: FilterGroup) {
	if (!isNarrowed(group)) return;
	if (group.multiple) return group.onChange([]);
	group.onChange(group.all);
}

/** A choice found by what was typed, with its filter. */
export type Hit = { group: FilterGroup; option: FilterOption };

/**
 * Finds the choices whose name, or whose filter's, holds every word typed, whatever their case,
 * in the filters' order; a filter's `all` left out, as picking it only undoes the filter.
 *
 *   "act" → Status: Active; "lead tag" → Lead tag: Champion, Lead tag: Buyer; "zzz" → none
 */
export function findHits(groups: readonly FilterGroup[], typed: string): Hit[] {
	const typedWords = typed
		.toLowerCase()
		.split(/\s+/)
		.filter((word) => word !== "");
	return groups.flatMap((group) =>
		group.options
			.filter((option) => group.multiple || option.value !== group.all)
			.filter((option) => {
				const searchedText = `${group.label} ${option.label}`.toLowerCase();
				return typedWords.every((word) => searchedText.includes(word));
			})
			.map((option) => ({ group, option })),
	);
}
