import { describe, expect, it } from "vitest";

import type { Tier, TierCost, TierShare } from "@/api";
import {
	coveredText,
	latestSentence,
	leadsThrough,
	listed,
	reachedPhrase,
	throughLabel,
	trendSeries,
} from "@/components/runs/coverage";

function tier(name: Tier, checked: number, planned: number): TierShare {
	return { tier: name, checked, planned };
}

function cost(name: Tier, leads: number, covered: number, coveredPercent: number | null): TierCost {
	return { tier: name, leads, checkUsd: 0.001, cumulativeUsd: 0.1, covered, coveredPercent };
}

const COSTS = [
	cost("fresh", 12, 12, 100),
	cost("active", 160, 160, 100),
	cost("quiet", 200, 200, 100),
	cost("dormant", 900, 401, 44),
];

describe("reachedPhrase", () => {
	it.each([
		[tier("fresh", 12, 12), "all 12 fresh"],
		[tier("dormant", 0, 900), "none of the 900 dormant"],
		[tier("quiet", 80, 200), "80 of the 200 quiet (40%)"],
		[tier("active", 0, 0), null],
	])("says %j as %j", (share, phrase) => {
		expect(reachedPhrase(share)).toBe(phrase);
	});
});

describe("listed", () => {
	it.each([
		[[], ""],
		[["a"], "a"],
		[["a", "b"], "a and b"],
		[["a", "b", "c"], "a, b and c"],
	])("joins %j as %j", (words, sentence) => {
		expect(listed(words)).toBe(sentence);
	});
});

describe("latestSentence", () => {
	const at = new Date(2026, 9, 21, 13).getTime();

	it("says how much of each tier with leads the latest run checked", () => {
		const tiers = [
			tier("fresh", 12, 12),
			tier("active", 160, 160),
			tier("quiet", 80, 200),
			tier("dormant", 0, 900),
		];

		expect(latestSentence(at, tiers)).toMatch(
			/checked all 12 fresh, all 160 active, 80 of the 200 quiet \(40%\) and none of the 900 dormant leads\.$/,
		);
	});

	it("leaves out the tiers with no leads", () => {
		const tiers = [tier("fresh", 0, 0), tier("active", 3, 3)];

		expect(latestSentence(at, tiers)).toMatch(/checked all 3 active leads\.$/);
	});

	it("says when the run had no one to check", () => {
		expect(latestSentence(at, [tier("fresh", 0, 0)])).toMatch(/had no leads to check\.$/);
	});
});

describe("throughLabel", () => {
	it.each([
		[0, "Fresh"],
		[1, "Fresh and active"],
		[2, "Fresh, active and quiet"],
		[3, "Every lead"],
	])("names the tiers a row covers through the one at %d: %j", (index, label) => {
		expect(throughLabel(COSTS, index)).toBe(label);
	});
});

describe("leadsThrough", () => {
	it("adds up the leads of a row's tiers", () => {
		expect([0, 1, 2, 3].map((index) => leadsThrough(COSTS, index))).toEqual([12, 172, 372, 1272]);
	});
});

describe("coveredText", () => {
	it.each([
		[cost("dormant", 900, 900, 100), "dormant 100%"],
		[cost("dormant", 900, 401, 44), "dormant 44% (401 of 900)"],
		[cost("dormant", 900, 0, 0), "dormant 0% (0 of 900)"],
		[cost("dormant", 0, 0, null), "no dormant leads"],
	])("says %j as %j", (covered, text) => {
		expect(coveredText(covered)).toBe(text);
	});
});

describe("trendSeries", () => {
	it("draws each tier with leads in every run, by its share checked", () => {
		const runs = [
			{ runId: "a", startedAt: 1, tiers: [tier("active", 3, 3), tier("quiet", 0, 0)] },
			{ runId: "b", startedAt: 2, tiers: [tier("active", 2, 4), tier("quiet", 1, 5)] },
		];

		const series = trendSeries(runs);

		expect(series.map((line) => [line.name, line.values])).toEqual([["Active", [100, 50]]]);
	});

	it("draws nothing without runs", () => {
		expect(trendSeries([])).toEqual([]);
	});
});
