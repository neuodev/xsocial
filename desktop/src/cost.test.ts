import { describe, expect, it } from "vitest";

import { monthlyCeiling, quietChecks, totalSpent } from "@/cost";

describe("quietChecks", () => {
	it.each([
		[200, 1904],
		[10, 95],
		[5000, 47619],
	])("checks at most %d cents' worth of quiet leads: %d", (cents, checks) => {
		expect(quietChecks(cents)).toBe(checks);
	});
});

describe("monthlyCeiling", () => {
	it.each([
		[200, 60],
		[10, 3],
	])("caps %d cents a day at $%d a month", (cents, dollars) => {
		expect(monthlyCeiling(cents)).toBeCloseTo(dollars);
	});
});

describe("totalSpent", () => {
	it("adds up what each day spent", () => {
		const day = (spentUsd: number) => ({ date: "2026-10-11", spentUsd });

		expect(totalSpent([day(0.3), day(1.2)])).toBeCloseTo(1.5);
		expect(totalSpent([])).toBe(0);
	});
});
