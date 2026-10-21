import type { SpendDay } from "@/api";

// What checking leads costs, in the window's own terms. The native side records what Apify
// actually charged (SpendDay.spentUsd); these are the estimates the Settings screen shows beside
// the daily budget, and the sums the usage chart's summary reads.

// What one lead's check costs when it posted nothing new: HarvestAPI's $0.001 for a profile
// without results, and Apify's $0.00005 for starting the run (src-tauri/src/sources.rs).
export const QUIET_CHECK_USD = 0.001_05;

// The days in a month, for monthly estimates.
const MONTH = 30;

// How many leads a daily budget can check in a day when none of them posted anything new: the
// most it can check. Each new post costs $0.002 more, so a day with posts checks fewer.
//
// | cents | dollars | quiet checks a day           |
// | ----- | ------- | ---------------------------- |
// | 200   | $2.00   | 2.00 / 0.00105 → 1,904       |
// | 10    | $0.10   | 0.10 / 0.00105 → 95          |
// | 5000  | $50.00  | 50.00 / 0.00105 → 47,619     |
export function quietChecks(cents: number): number {
	return Math.floor(cents / 100 / QUIET_CHECK_USD);
}

// The most a daily budget can cost in a month: every day spending all of it.
//
// | cents | at most a month    |
// | ----- | ------------------ |
// | 200   | 2.00 × 30 = $60    |
// | 10    | $3                 |
export function monthlyCeiling(cents: number): number {
	return (cents / 100) * MONTH;
}

// A period of the runs' spending added up, in US dollars: $0.30 and $1.20 add up to $1.50; no
// days, $0.
export function totalSpent(days: readonly SpendDay[]): number {
	return days.reduce((sum, day) => sum + day.spentUsd, 0);
}
