import { describe, expect, it } from "vitest";

import { corners, spoken } from "@/cross";

// High 2, Medium 3, Low 5, Not judged 0: 20%, 30%, 50%, 0%.
const ARMS = [
	{ name: "High", value: 2 },
	{ name: "Medium", value: 3 },
	{ name: "Low", value: 5 },
	{ name: "Not judged", value: 0 },
];

describe("corners", () => {
	const placed = corners(ARMS);

	it("puts each point as far out along its arm as its share of all", () => {
		// The centre is (220, 160); an arm is 90 long.
		expect(placed.map((corner) => [corner.name, corner.x, corner.y])).toEqual([
			["High", 220, 142],
			["Medium", 247, 160],
			["Low", 220, 205],
			["Not judged", 220, 160],
		]);
	});

	it("gives each its share in whole percent", () => {
		expect(placed.map((corner) => corner.percent)).toEqual([20, 30, 50, 0]);
	});

	it("lines the labels up: centred top and bottom, outward at the sides", () => {
		expect(placed.map((corner) => corner.anchor)).toEqual(["middle", "start", "middle", "end"]);
	});

	it("spreads three arms evenly: top, lower right, lower left", () => {
		const three = corners([
			{ name: "High", value: 1 },
			{ name: "Medium", value: 1 },
			{ name: "Low", value: 1 },
		]);

		expect(three.map((corner) => [corner.name, corner.anchor])).toEqual([
			["High", "middle"],
			["Medium", "start"],
			["Low", "end"],
		]);
		expect(three.map((corner) => corner.y > 160)).toEqual([false, true, true]);
	});

	it("places nothing when every arm is 0", () => {
		expect(corners([{ name: "High", value: 0 }])).toEqual([]);
	});
});

describe("spoken", () => {
	it("reads each arm's share", () => {
		expect(spoken(corners(ARMS))).toBe("High 20%, Medium 30%, Low 50%, Not judged 0%");
	});
});
