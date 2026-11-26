import { STAGES, type Stage, StageSchema, SubjectTagIdSchema, UserIdSchema } from "@xsocial/common";
import { STAGE_NAMES } from "@xsocial/ui";
import { sum } from "remeda";
import { z } from "zod";

import { BANDS, type Band, type LeadCounts, type LeadsQuery, TIERS, type Tier } from "@/api";
import { TIER_LABELS } from "@/components/runs/tiers";

// The rules behind the Leads screen's filters, kept apart from React so they are tested on their
// own (criteria.test.ts). Each filter holds the values any of which a lead must have, none
// meaning every lead (src-tauri/src/search.rs): its status, a tier of the order a run checks the
// leads in (src-tauri/src/priority.rs) or Archived; its importance, a band within its tier; its
// owner; its lead tags; and its companies' tags.
//
//   Status: Fresh 1,165 · Active 167 ✓ · Quiet 0 ✓ · Dormant 0 · Archived 4
//   Importance: High 10 · Medium 49 · Other 108

/** The Leads screen's filters: its query (api.ts, `LeadsQuery`) but the search. */
export type LeadFilters = Omit<LeadsQuery, "search">;

/** No filter: every lead. */
export const NO_FILTERS: LeadFilters = {
	tiers: [],
	importance: [],
	owners: [],
	leadTags: [],
	companyTags: [],
	stages: [],
};

/**
 * The filters, as remembered across launches (hooks/remembered.ts); the stages none in those
 * remembered before leads had stages.
 */
export const LeadFiltersSchema: z.ZodType<LeadFilters> = z.strictObject({
	tiers: z.array(z.enum(TIERS)),
	importance: z.array(z.enum(BANDS)),
	owners: z.array(UserIdSchema),
	leadTags: z.array(SubjectTagIdSchema),
	companyTags: z.array(SubjectTagIdSchema),
	stages: z.array(StageSchema).default([]),
});

/** One choice of a filter: what it is, its name, and how many leads it keeps (null uncounted). */
export type Choice<T> = { value: T; label: string; count: number | null };

/** The status filter's value for the archived leads, beside the tiers'. */
export const ARCHIVED = "archived";

/** Each band's name, the name of its leads, and what it holds. */
const BAND_LABELS: Record<Band, { name: string; leads: string; detail: string }> = {
	high: {
		name: "High",
		leads: "with a high-importance post",
		detail: "a post of high importance in the last 60 days",
	},
	medium: {
		name: "Medium",
		leads: "with a medium-importance post",
		detail: "a post of medium importance in the last 60 days, none of high",
	},
	other: {
		name: "Other",
		leads: "with no high- or medium-importance post",
		detail: "no post of high or medium importance in the last 60 days",
	},
};

/**
 * The tiers as the status filter's choices, in the order a run checks them, each with its
 * count; no counts before they are counted.
 *
 *   counts { fresh: 1165, active: { all: 167, … }, quiet: { all: 0, … }, dormant: 0, … }
 *     → Fresh 1,165, Active 167, Quiet 0, Dormant 0
 */
export function tierChoices(counts: LeadCounts | null): Choice<Tier>[] {
	return TIERS.map((tier) => ({
		value: tier,
		label: TIER_LABELS[tier].name,
		count: tierCount(counts, tier),
	}));
}

/**
 * The bands as the importance filter's choices, each counting its leads in the tiers ticked (in
 * every tier when none is). Fresh and dormant leads have no posts to judge, so they are all
 * Other.
 *
 *   tiers [active], counts active { high: 10, medium: 49, other: 108 } → High 10, Medium 49,
 *     Other 108
 *   tiers [active, fresh], fresh 1,165 → High 10, Medium 49, Other 108 + 1,165 = 1,273
 */
export function bandChoices(counts: LeadCounts | null, tiers: readonly Tier[]): Choice<Band>[] {
	const within = tiers.length === 0 ? TIERS : tiers;
	return BANDS.map((band) => ({
		value: band,
		label: BAND_LABELS[band].name,
		count: bandCount(counts, { tiers: within, band }),
	}));
}

/**
 * The status filter after its choices became `ticked`: the tiers ticked, or Archived, which
 * lists the archived leads apart and so never stands with a tier. Ticking Archived unticks the
 * tiers; ticking a tier under Archived unticks it.
 *
 * | archived before | ticked now         | archived | tiers            |
 * | --------------- | ------------------ | -------- | ---------------- |
 * | no              | [active, quiet]    | no       | [active, quiet]  |
 * | no              | [active, archived] | yes      | []               |
 * | yes             | [archived, fresh]  | no       | [fresh]          |
 * | yes             | []                 | no       | []               |
 */
export function statusOf(
	ticked: readonly string[],
	archived: boolean,
): { archived: boolean; tiers: Tier[] } {
	const tiers = ticked.flatMap(tierOf);
	if (ticked.includes(ARCHIVED) && !archived) return { archived: true, tiers: [] };
	return { archived: false, tiers };
}

/** The tier a status value names, as a list of it; none for Archived: "active" → ["active"]. */
function tierOf(value: string): Tier[] {
	const parsed = z.enum(TIERS).safeParse(value);
	if (!parsed.success) return [];
	return [parsed.data];
}

/**
 * What the filters keep, as the list's header says it: their tier and band, when at most one of
 * each is ticked and nothing else narrows the list; else that the filters are applied.
 *
 * | filters                     | detail                                                       |
 * | --------------------------- | ------------------------------------------------------------ |
 * | none                        | "Every lead."                                                |
 * | active                      | "Posted in the last 14 days."                                |
 * | active, high                | "Posted in the last 14 days, with a post of high importance  |
 * |                             | in the last 60 days."                                        |
 * | active, quiet; or a tag     | "Matching the filters."                                      |
 */
export function filtersDetail(filters: LeadFilters): string {
	if (!isDescribed(filters)) return "Matching the filters.";
	return `${standingText(oneOrNone(filters.tiers), oneOrNone(filters.importance))}.`;
}

/**
 * Where a lead stands, said: its tier's meaning and its band's, either left out for none.
 *
 *   active, high → "Posted in the last 14 days, with a post of high importance in the last 60
 *     days"; null, null → "Every lead"
 */
export function standingText(tier: Tier | null, band: Band | null): string {
	const leads = tier === null ? "Every lead" : TIER_LABELS[tier].detail;
	if (band === null) return leads;
	return `${leads}, with ${BAND_LABELS[band].detail}`;
}

/**
 * What an empty list says: its leads named by their tier and band, when the filters can be said
 * so (`filtersDetail`); else that none matches the filters.
 *
 * | search, filters   | text                                             |
 * | ----------------- | ------------------------------------------------ |
 * | "", none          | "No leads yet."                                  |
 * | "", active        | "No active leads."                               |
 * | "", quiet, high   | "No quiet leads with a high-importance post."    |
 * | "omar", fresh     | "No fresh leads match “omar”."                   |
 * | "", a tag         | "No leads match the filters."                    |
 * | "omar", a tag     | "No leads match “omar” and the filters."         |
 */
export function noneText(search: string, filters: LeadFilters): string {
	if (!isDescribed(filters)) {
		if (search === "") return "No leads match the filters.";
		return `No leads match “${search}” and the filters.`;
	}
	const leads = leadsNamed(oneOrNone(filters.tiers), oneOrNone(filters.importance));
	if (search === "" && leads === "leads") return "No leads yet.";
	if (search === "") return `No ${leads}.`;
	return `No ${leads} match “${search}”.`;
}

/**
 * Whether the filters can be said as one tier and one band: at most one of each ticked, and no
 * owner, tag or stage narrowing the list.
 */
function isDescribed(filters: LeadFilters): boolean {
	const otherFilters = [filters.owners, filters.leadTags, filters.companyTags, filters.stages];
	if (otherFilters.some((values) => values.length > 0)) return false;
	return filters.tiers.length <= 1 && filters.importance.length <= 1;
}

/**
 * The stages as the stage filter's choices, Warm first, as the one a member acts on (connect
 * now), then the rest in the cycle's order; uncounted.
 *
 *   → Warm, New, Warming, Invited, Connected, Messaged, Converted, Cold, Abandoned
 */
export function stageChoices(): Choice<Stage>[] {
	const warmFirst: Stage[] = ["warm", ...STAGES.filter((stage) => stage !== "warm")];
	return warmFirst.map((stage) => ({
		value: stage,
		label: STAGE_NAMES[stage],
		count: null,
	}));
}

/** The one value of a list of at most one, or null for none: ["active"] → "active", [] → null. */
function oneOrNone<T>(values: readonly T[]): T | null {
	const first = values.at(0);
	if (first === undefined) return null;
	return first;
}

/**
 * The leads of a tier and band, named: "leads", "active leads", "quiet leads with a
 * high-importance post", "leads with a high-importance post".
 */
function leadsNamed(tier: Tier | null, band: Band | null): string {
	const leads = tier === null ? "leads" : `${tier} leads`;
	if (band === null) return leads;
	return `${leads} ${BAND_LABELS[band].leads}`;
}

/** A tier's count; null before they are counted. */
function tierCount(counts: LeadCounts | null, tier: Tier): number | null {
	if (counts === null) return null;
	if (tier === "fresh") return counts.fresh;
	if (tier === "dormant") return counts.dormant;
	return counts[tier].all;
}

/**
 * The leads of `band` across `tiers`: an active or quiet tier's leads of that band, and every
 * fresh or dormant lead for Other, the only band they have; null before they are counted.
 */
function bandCount(
	counts: LeadCounts | null,
	within: { tiers: readonly Tier[]; band: Band },
): number | null {
	if (counts === null) return null;
	return sum(within.tiers.map((tier) => bandCountIn(counts, tier, within.band)));
}

/**
 * The leads of `band` in one tier: an active or quiet tier's own count of it, as those have
 * posts in the last 60 days to judge; for fresh and dormant, all of them as Other, 0 as High or
 * Medium.
 */
function bandCountIn(counts: LeadCounts, tier: Tier, band: Band): number {
	if (tier === "active" || tier === "quiet") return counts[tier][band];
	if (band !== "other") return 0;
	return counts[tier];
}
