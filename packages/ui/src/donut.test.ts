import { describe, expect, it } from "vitest";

import { shares } from "@/donut";

describe("shares", () => {
	it("rounds each part to a whole percent", () => {
		expect(shares([172, 1160])).toEqual([13, 87]);
	});

	it("adds up to exactly 100, giving the point left over to the part rounding cut most", () => {
		// 1/3 each is 33.33…: rounded on their own they would add up to 99.
		expect(shares([1, 1, 1])).toEqual([34, 33, 33]);
		// 16.67, 16.67, 66.67: rounded on their own they would add up to 101. Rounded down they
		// add up to 98; rounding cut each by as much, so the 2 points go to the first two.
		expect(shares([1, 1, 4])).toEqual([17, 17, 66]);
	});

	it("gives a part of nothing 0%", () => {
		expect(shares([1, 0])).toEqual([100, 0]);
	});

	it("has no shares of a whole of 0", () => {
		expect(shares([0, 0])).toEqual([null, null]);
	});
});
