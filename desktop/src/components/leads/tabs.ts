import { z } from "zod";

import { BANDS, type Band, type LeadCounts, TIERS, type Tier } from "@/api";
import { TIER_LABELS } from "@/components/runs/tiers";

// The rules behind the Leads screen's tabs and band filter, kept apart from React so they are
// tested on their own (tabs.test.ts). They follow the order a run checks the leads in
// (src-tauri/src/priority.rs): a tier tab each, in that order, and within Active and Quiet, whose
// leads have posts to judge, a band of importance each, picked in the toolbar's filter menu.
//
//   (All 1,332) (Fresh 1,165) (Active 167) (Quiet 0) (Dormant 0)          ← the tabs
//   Every band 167 · High 10 · Medium 49 · Other 108   ← the filter, only under Active or Quiet

// The tab open: a tier and a band of it; null for all of them.
export type Tab = { tier: Tier | null; importance: Band | null };

export const ALL: Tab = { tier: null, importance: null };

// The tab open, as remembered across launches (hooks/remembered.ts).
export const TabSchema: z.ZodType<Tab> = z.strictObject({
	tier: z.enum(TIERS).nullable(),
	importance: z.enum(BANDS).nullable(),
});

// One tab as its pill shows it: its name, how many leads it holds (null while not counted), and
// what opening it shows.
export type TabData = { label: string; count: number | null; tab: Tab };

// The tiers that split into bands: their leads have posts in the last 60 days to judge. Fresh
// and dormant leads have none, so they would all be Other.
const BANDED: readonly Tier[] = ["active", "quiet"];

// Each band's pill, the name of its leads, and what it holds.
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

// The tier tabs, All first, each with its count.
//
//   counts { all: 1332, fresh: 1165, active: { all: 167, … }, quiet: { all: 0, … }, dormant: 0 }
//     → All 1,332, Fresh 1,165, Active 167, Quiet 0, Dormant 0
//   counts null (not counted yet) → the same tabs, no counts
export function tierTabs(counts: LeadCounts | null): TabData[] {
	return [
		{ label: "All", count: allCount(counts), tab: ALL },
		...TIERS.map((tier) => ({
			label: TIER_LABELS[tier].name,
			count: tierCount(counts, tier),
			tab: { tier, importance: null },
		})),
	];
}

// The band tabs of the tier open, its All first; none for a tier that does not split, or for
// All.
//
//   tier active, counts active { all: 167, high: 10, medium: 49, other: 108 }
//     → All 167, High 10, Medium 49, Other 108
//   tier fresh, or none → []
export function bandTabs(counts: LeadCounts | null, tier: Tier | null): TabData[] {
	if (tier === null || !BANDED.includes(tier)) return [];
	return [
		{ label: "All", count: tierCount(counts, tier), tab: { tier, importance: null } },
		...BANDS.map((band) => ({
			label: BAND_LABELS[band].name,
			count: bandCount(counts, tier, band),
			tab: { tier, importance: band },
		})),
	];
}

// Whether two tabs are the same one.
export function sameTab(one: Tab, other: Tab): boolean {
	return one.tier === other.tier && one.importance === other.importance;
}

// What a tab holds, as the line under the tabs says it.
//
// | tab           | detail                                                                   |
// | ------------- | ------------------------------------------------------------------------ |
// | all           | "Every lead."                                                            |
// | fresh         | "Never checked: asked for their latest post."                            |
// | active        | "Posted in the last 14 days."                                            |
// | active, high  | "Posted in the last 14 days, with a post of high importance in the last  |
// |               | 60 days."                                                                |
export function tabDetail(tab: Tab): string {
	if (tab.tier === null) return "Every lead.";
	const tier = TIER_LABELS[tab.tier].detail;
	if (tab.importance === null) return `${tier}.`;
	return `${tier}, with ${BAND_LABELS[tab.importance].detail}.`;
}

// What an empty tab says.
//
// | search, tab       | text                                                     |
// | ----------------- | -------------------------------------------------------- |
// | "", all           | "No leads yet."                                          |
// | "", active        | "No active leads."                                       |
// | "", quiet, high   | "No quiet leads with a high-importance post."            |
// | "omar", all       | "No leads match “omar”."                                 |
// | "omar", fresh     | "No fresh leads match “omar”."                           |
export function noneText(search: string, tab: Tab): string {
	const leads = tabLeads(tab);
	if (search === "" && tab.tier === null) return "No leads yet.";
	if (search === "") return `No ${leads}.`;
	return `No ${leads} match “${search}”.`;
}

// The leads a tab holds, named: "leads", "active leads", "quiet leads with a high-importance
// post".
function tabLeads(tab: Tab): string {
	if (tab.tier === null) return "leads";
	if (tab.importance === null) return `${tab.tier} leads`;
	return `${tab.tier} leads ${BAND_LABELS[tab.importance].leads}`;
}

function allCount(counts: LeadCounts | null): number | null {
	if (counts === null) return null;
	return counts.all;
}

function tierCount(counts: LeadCounts | null, tier: Tier): number | null {
	if (counts === null) return null;
	if (tier === "fresh") return counts.fresh;
	if (tier === "dormant") return counts.dormant;
	return counts[tier].all;
}

// A band's count; only active and quiet have bands.
function bandCount(counts: LeadCounts | null, tier: Tier, band: Band): number | null {
	if (counts === null) return null;
	if (tier === "active" || tier === "quiet") return counts[tier][band];
	return null;
}
