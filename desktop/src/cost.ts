import type { RunSpend } from "@/api";

// What checking leads costs, in the window's own terms. The native side records what Apify
// actually charged (RunSpend.spentUsd); these are the estimates the Settings screen shows beside
// the run budget, and the sums the usage chart's summary reads.

// What one lead's check costs when it posted nothing new: HarvestAPI's $0.001 for a profile
// without results, and Apify's $0.00005 for starting the run (src-tauri/src/sources.rs).
export const QUIET_CHECK_USD = 0.001_05;

// The days in a month, for monthly estimates.
const MONTH = 30;

// How many leads one run's budget can check when none of them posted anything new: the most a
// run can check. Each new post costs $0.002 more, so a run that finds posts checks fewer.
//
// | cents | dollars | quiet checks a run           |
// | ----- | ------- | ---------------------------- |
// | 100   | $1.00   | 1.00 / 0.00105 → 952         |
// | 10    | $0.10   | 0.10 / 0.00105 → 95          |
// | 5000  | $50.00  | 50.00 / 0.00105 → 47,619     |
export function quietChecks(cents: number): number {
	return Math.floor(cents / 100 / QUIET_CHECK_USD);
}

// The most the scheduled runs can cost in a month, every one spending its whole budget. Runs
// started by hand come on top.
//
// | cents | runs a day | at most a month          |
// | ----- | ---------- | ------------------------ |
// | 100   | 2          | 1.00 × 2 × 30 = $60      |
// | 10    | 2          | $6                       |
// | 100   | 0          | $0: nothing is scheduled |
export function monthlyCeiling({ cents, runsADay }: { cents: number; runsADay: number }): number {
	return (cents / 100) * runsADay * MONTH;
}

// What some runs spent, added up, in US dollars: $0.30 and $1.20 add up to $1.50; no runs, $0.
export function totalSpent(runs: readonly RunSpend[]): number {
	return runs.reduce((sum, run) => sum + run.spentUsd, 0);
}
