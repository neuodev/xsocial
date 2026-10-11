import { describe, expect, it } from "vitest";

import { area, curve, points, top } from "@/curve";

describe("top", () => {
	it.each([
		[0, 1],
		[0.5, 1],
		[7, 8],
		[180, 200],
		[200, 250],
		[3400, 4000],
		[9500, 15000],
	])("puts the top of %d at %d", (highest, expected) => {
		expect(top(highest)).toBeCloseTo(expected);
	});
});

describe("points", () => {
	it("spreads values from edge to edge, zero at the bottom", () => {
		expect(points([0, 50, 100], { width: 100, height: 50, max: 100 })).toEqual([
			{ x: 0, y: 50 },
			{ x: 50, y: 25 },
			{ x: 100, y: 0 },
		]);
	});

	it("puts a single value in the middle", () => {
		expect(points([10], { width: 100, height: 50, max: 20 })).toEqual([{ x: 50, y: 25 }]);
	});

	it("keeps a value past the top inside the plot", () => {
		expect(points([0, 300], { width: 10, height: 10, max: 100 }).at(1)).toEqual({ x: 10, y: 0 });
	});

	it("places nothing when there are no values", () => {
		expect(points([], { width: 100, height: 50, max: 1 })).toEqual([]);
	});
});

describe("curve", () => {
	it("draws nothing for no points and a bare move for one", () => {
		expect(curve([])).toBe("");
		expect(curve([{ x: 5, y: 5 }])).toBe("M5,5");
	});

	it("draws a straight segment between two points", () => {
		expect(
			curve([
				{ x: 0, y: 30 },
				{ x: 30, y: 0 },
			]),
		).toBe("M0,30 C10,20 20,10 30,0");
	});

	// Flat runs (days with no usage) must stay on the baseline, not dip below it.
	it("stays flat between equal values next to a rise", () => {
		const path = curve([
			{ x: 0, y: 50 },
			{ x: 10, y: 50 },
			{ x: 20, y: 0 },
		]);
		expect(path.startsWith("M0,50 C3.33,50 6.67,50 10,50")).toBe(true);
	});

	it("closes the area down to the bottom", () => {
		expect(
			area(
				[
					{ x: 0, y: 30 },
					{ x: 30, y: 0 },
				],
				40,
			),
		).toBe("M0,30 C10,20 20,10 30,0 L30,40 L0,40 Z");
	});
});
