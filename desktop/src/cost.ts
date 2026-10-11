import type { Day } from "@/api";

// What collecting from LinkedIn costs, in the window's own terms. The native side records what
// Apify actually charged (Day.costUsd); these are the estimates the Settings screen shows before
// anything has run, and the sums the usage chart's summary reads.

// HarvestAPI's price per item, posts and comments alike: $2 per 1,000. Apify's own discounts on
// bigger plans make the real price a little lower, so estimates from it err on the safe side.
export const PRICE_PER_ITEM = 0.002;

// The days in a month, for monthly estimates.
const MONTH = 30;

// The most a budget can cost in a month: every run using all of it.
//
// | items per run | runs a day | at most a month              |
// | ------------- | ---------- | ---------------------------- |
// | 100           | 2          | 100 × 2 × 30 = 6,000 → $12   |
// | 500           | 2          | 30,000 items → $60           |
// | 100           | 0          | $0: nothing is scheduled     |
export function monthlyCeiling({ items, runsADay }: { items: number; runsADay: number }): number {
	return items * runsADay * MONTH * PRICE_PER_ITEM;
}

// A period of usage added up: items used and the budget allowed, what the runs would have
// collected without a budget, what that missed, and what Apify charged.
//
// For example, two days, each with a budget of 200:
//
// | day | used | demand | cost  |
// | --- | ---- | ------ | ----- |
// | 1   | 120  | 120    | $0.24 |
// | 2   | 200  | 350    | $0.40 |
//
// add up to used 320, budget 400, demand 470, missed 150 (all on day 2, which ran out), $0.64.
export function total(days: readonly Day[]) {
	const sum = (pick: (day: Day) => number) => days.reduce((acc, day) => acc + pick(day), 0);
	return {
		used: sum((day) => day.used),
		budget: sum((day) => day.budget),
		demand: sum((day) => day.demand),
		missed: sum((day) => Math.max(0, day.demand - day.used)),
		costUsd: sum((day) => day.costUsd),
	};
}
