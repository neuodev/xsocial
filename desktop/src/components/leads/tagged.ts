import { type SubjectTag, type SubjectTagId, SubjectTagIdSchema } from "@xsocial/common";
import { FILTER_MODES, type FilterMode } from "@xsocial/ui";
import { isDefined } from "remeda";
import { z } from "zod";

import type { Lead, TagFilter } from "@/api";

// The rules behind the Leads screen's tag filters, kept apart from React so they are tested on
// their own (tagged.test.ts): a lead's own tags, and the tags of the companies it works at.

/** A tag filter's picks, as remembered across launches (hooks/remembered.ts). */
export const PickedTagsSchema = z.strictObject({
	values: z.array(SubjectTagIdSchema),
	mode: z.enum(FILTER_MODES),
});

export type PickedTags = z.infer<typeof PickedTagsSchema>;

/** No tags picked: the filter as it starts, and as its ✕ leaves it. */
export const NO_TAGS: PickedTags = { values: [], mode: "any" };

/** The picks as the search takes them; none while nothing is picked. */
export function tagFilterOf(picked: PickedTags): TagFilter | null {
	if (picked.values.length === 0) return null;
	return { ids: picked.values, mode: picked.mode };
}

/**
 * The company tags a lead's row shows while a company-tag filter includes some: those of its
 * companies the filter names; none without one, or for one excluding them.
 *
 *   lead at [hiring, fintech], filter any of [hiring] → [hiring]; exclude [hiring] → []
 */
export function matchedCompanyTags(lead: Lead, filter: TagFilter | null): SubjectTagId[] {
	if (filter === null || filter.mode === "exclude") return [];
	return lead.companyTagIds.filter((id) => filter.ids.includes(id));
}

/** A tag filter, with its set's tags to name it. */
export type NamedFilter = {
	filter: TagFilter | null;
	tagById: ReadonlyMap<SubjectTagId, SubjectTag>;
};

/**
 * What the tag filters keep, as the list's header says it after its tab's sentence; nothing
 * without any.
 *
 *   lead any of [Champion, Buyer]          → "Tagged “Champion” or “Buyer”."
 *   lead exclude [Buyer], company [Hiring] → "Not tagged “Buyer”, at a company tagged “Hiring”."
 */
export function tagsDetail(lead: NamedFilter, company: NamedFilter): string {
	const phrases = [leadPhrase(lead), companyPhrase(company)].filter((phrase) => phrase !== null);
	if (phrases.length === 0) return "";
	const sentence = phrases.join(", ");
	return `${sentence.charAt(0).toUpperCase()}${sentence.slice(1)}.`;
}

// "tagged “A” or “B”", "tagged “A” and “B”", "not tagged “A”"; none without the filter.
function leadPhrase({ filter, tagById }: NamedFilter): string | null {
	if (filter === null) return null;
	if (filter.mode === "exclude") return `not tagged ${listed(filter.ids, tagById, "or")}`;
	return `tagged ${listed(filter.ids, tagById, joinerOf(filter.mode))}`;
}

// "at a company tagged “A” or “B”", "at no company tagged “A”"; none without the filter.
function companyPhrase({ filter, tagById }: NamedFilter): string | null {
	if (filter === null) return null;
	if (filter.mode === "exclude") return `at no company tagged ${listed(filter.ids, tagById, "or")}`;
	return `at a company tagged ${listed(filter.ids, tagById, joinerOf(filter.mode))}`;
}

// "and" between tags all held, "or" between tags any is.
function joinerOf(mode: FilterMode): string {
	if (mode === "all") return "and";
	return "or";
}

// Tags quoted by name, the last two joined: "“A”", "“A” or “B”", "“A”, “B” and “C”"; a tag
// removed meanwhile is left out.
function listed(
	ids: readonly SubjectTagId[],
	tagById: ReadonlyMap<SubjectTagId, SubjectTag>,
	joiner: string,
): string {
	const names = ids
		.map((id) => tagById.get(id))
		.filter(isDefined)
		.map((tag) => `“${tag.name}”`);
	const last = names.at(-1);
	if (names.length < 2 || last === undefined) return names.join("");
	return `${names.slice(0, -1).join(", ")} ${joiner} ${last}`;
}
