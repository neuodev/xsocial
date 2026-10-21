import { describe, expect, it } from "vitest";

import { level, months, weeks } from "@/calendar";

describe("weeks", () => {
	// From Sunday Oct 4, 2026 to Tuesday Oct 13: 2 on Oct 5, 4 on Oct 12.
	const grid = weeks("2026-10-04", "2026-10-13", [
		{ date: "2026-10-05", count: 2 },
		{ date: "2026-10-12", count: 4 },
	]);

	it("lays the days out a column a week, Sunday first", () => {
		expect(grid.length).toBe(2);
		expect(grid.at(0)?.map((cell) => cell?.date)).toEqual([
			"2026-10-04",
			"2026-10-05",
			"2026-10-06",
			"2026-10-07",
			"2026-10-08",
			"2026-10-09",
			"2026-10-10",
		]);
	});

	it("leaves the days after today empty", () => {
		expect(grid.at(1)?.map((cell) => cell?.date ?? null)).toEqual([
			"2026-10-11",
			"2026-10-12",
			"2026-10-13",
			null,
			null,
			null,
			null,
		]);
	});

	it("shades each day by its count against the busiest", () => {
		expect(grid.at(0)?.at(1)).toEqual({ date: "2026-10-05", count: 2, level: 2 });
		expect(grid.at(1)?.at(1)).toEqual({ date: "2026-10-12", count: 4, level: 4 });
		expect(grid.at(1)?.at(0)).toEqual({ date: "2026-10-11", count: 0, level: 0 });
	});

	it("counts days by the calendar across a change of clocks", () => {
		// Clocks change in late October in much of the world: still a day a square.
		const autumn = weeks("2026-10-25", "2026-11-07", []);
		expect(autumn.at(1)?.at(0)?.date).toBe("2026-11-01");
		expect(autumn.at(1)?.at(6)?.date).toBe("2026-11-07");
	});

	it("draws nothing for a range that ends before it starts", () => {
		expect(weeks("2026-10-11", "2026-10-04", [])).toEqual([]);
	});
});

describe("level", () => {
	const cases: [number, number, number][] = [
		[0, 8, 0],
		[1, 8, 1],
		[2, 8, 1],
		[4, 8, 2],
		[6, 8, 3],
		[8, 8, 4],
		[3, 0, 0],
	];
	it.each(cases)("draws %d of a busiest %d at level %d", (count, busiest, expected) => {
		expect(level(count, busiest)).toBe(expected);
	});
});

describe("months", () => {
	it("names each month over its first Sunday's week", () => {
		const grid = weeks("2026-10-04", "2026-11-10", []);
		expect(months(grid).map((month) => month.column)).toEqual([0, 4]);
	});

	it("leaves out a month whose name the next would crowd", () => {
		const grid = weeks("2026-09-27", "2026-10-20", []);
		expect(months(grid).map((month) => month.column)).toEqual([1]);
	});
});
