import { describe, expect, it } from "vitest";

import { monthlyCeiling, total } from "@/cost";

describe("monthlyCeiling", () => {
	it.each([
		[100, 2, 12],
		[500, 2, 60],
		[100, 0, 0],
	])("caps %d items a run, %d runs a day, at $%d a month", (items, runsADay, dollars) => {
		expect(monthlyCeiling({ items, runsADay })).toBeCloseTo(dollars);
	});
});

describe("total", () => {
	it("adds up a period, counting what ran out as missed", () => {
		const day = (used: number, demand: number) => ({
			date: "2026-10-11",
			used,
			budget: 200,
			demand,
			costUsd: used * 0.002,
		});

		const sums = total([day(120, 120), day(200, 350)]);

		expect(sums).toMatchObject({ used: 320, budget: 400, demand: 470, missed: 150 });
		expect(sums.costUsd).toBeCloseTo(0.64);
	});

	it("adds up nothing to zeros", () => {
		expect(total([])).toEqual({ used: 0, budget: 0, demand: 0, missed: 0, costUsd: 0 });
	});
});
