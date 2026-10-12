import { describe, expect, it } from "vitest";

import { rows, type Series } from "@/chart";

const used: Series = { name: "Used", values: [3, 5], style: "area", tone: "link" };
const budget: Series = { name: "Budget", values: [10], style: "line", tone: "mute" };

describe("rows", () => {
	it("puts each series' value of a day under its key", () => {
		expect(rows(["Oct 11", "Oct 12"], [used])).toEqual([
			{ label: "Oct 11", s0: 3 },
			{ label: "Oct 12", s0: 5 },
		]);
	});

	it("leaves a gap for a day a series has no value", () => {
		expect(rows(["Oct 11", "Oct 12"], [used, budget])).toEqual([
			{ label: "Oct 11", s0: 3, s1: 10 },
			{ label: "Oct 12", s0: 5, s1: null },
		]);
	});
});
