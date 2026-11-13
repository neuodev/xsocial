import { RunIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { monthlyCeiling, quietChecks, totalSpent } from "@/cost";

describe("quietChecks", () => {
	it.each([
		[100, 952],
		[10, 95],
		[5000, 47619],
	])("checks at most %d cents' worth of quiet leads in a run: %d", (cents, checks) => {
		expect(quietChecks(cents)).toBe(checks);
	});
});

describe("monthlyCeiling", () => {
	it.each([
		[100, 2, 60],
		[10, 2, 6],
		[100, 0, 0],
	])("caps %d cents a run, %d runs a day, at $%d a month", (cents, runsADay, dollars) => {
		expect(monthlyCeiling({ cents, runsADay })).toBeCloseTo(dollars);
	});
});

describe("totalSpent", () => {
	it("adds up what each run spent", () => {
		const runId = RunIdSchema.parse("run");
		const run = (spentUsd: number) => ({ runId, startedAt: 1, spentUsd });

		expect(totalSpent([run(0.3), run(1.2)])).toBeCloseTo(1.5);
		expect(totalSpent([])).toBe(0);
	});
});
