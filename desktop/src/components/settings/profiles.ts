import type { LinkedinPlan, SourceCounts } from "@xsocial/common";

import { count } from "@/format";

/**
 * What Settings → LinkedIn health says about the profiles a LinkedIn account viewed
 * (docs/visits.md §6), worked out apart from React so it is tested alone: counts against their
 * limits, and the chart's days.
 */

/** Each LinkedIn plan's name, as the plan select and the members' rows show it. */
export const NAME_BY_PLAN: Record<LinkedinPlan, string> = {
	free: "Free",
	premium: "Premium",
	"sales-navigator": "Sales Navigator",
};

/** Adds up the profiles viewed from both sources: { xsocial: 90, own: 44 } → 134. */
export function sumSources(counts: SourceCounts): number {
	return counts.xsocial + counts.own;
}

/**
 * Writes a count against its limit, or alone when there is none.
 *
 *     { count: 134, limit: 200 }   → "134 / 200"
 *     { count: 2140, limit: 3400 } → "2,140 / 3,400"
 *     { count: 134, limit: null }  → "134"
 */
export function describeAgainstLimit(counted: { count: number; limit: number | null }): string {
	if (counted.limit === null) return count(counted.count);
	return `${count(counted.count)} / ${count(counted.limit)}`;
}

/**
 * Writes the profiles viewed by source, the member's own named `ownName`: "yours" to them,
 * "their own" to an admin.
 *
 *     { xsocial: 90, own: 44 }, "yours"     → "90 Xsocial · 44 yours"
 *     { xsocial: 90, own: 44 }, "their own" → "90 Xsocial · 44 their own"
 */
export function describeSources(counts: SourceCounts, ownName: "yours" | "their own"): string {
	return `${count(counts.xsocial)} Xsocial · ${count(counts.own)} ${ownName}`;
}

/** How the chart names a day: its month, short, and its day of the month. */
const CHART_DAY_FORMAT = new Intl.DateTimeFormat("en-US", {
	month: "short",
	day: "numeric",
	timeZone: "UTC",
});

/**
 * Names a local date as the chart's labels do: "2026-11-22" → "Nov 22". The date is read as UTC
 * and written as UTC, so no time zone moves it a day.
 */
export function formatChartDay(date: string): string {
	return CHART_DAY_FORMAT.format(new Date(`${date}T00:00:00Z`));
}
