import { describe, expect, it } from "vitest";

import {
	describeAgainstLimit,
	describeSources,
	formatChartDay,
	sumSources,
} from "@/components/settings/profiles";

describe("sumSources", () => {
	it("adds Xsocial's and the member's own", () => {
		expect(sumSources({ xsocial: 90, own: 44 })).toBe(134);
	});
});

describe("describeAgainstLimit", () => {
	it.each([
		[{ count: 134, limit: 200 }, "134 / 200"],
		[{ count: 2140, limit: 3400 }, "2,140 / 3,400"],
		[{ count: 134, limit: null }, "134"],
	])("%o → %s", (counted, text) => {
		expect(describeAgainstLimit(counted)).toBe(text);
	});
});

describe("describeSources", () => {
	it("names the member's own as its reader calls it", () => {
		expect(describeSources({ xsocial: 90, own: 44 }, "yours")).toBe("90 Xsocial · 44 yours");
		expect(describeSources({ xsocial: 90, own: 44 }, "their own")).toBe(
			"90 Xsocial · 44 their own",
		);
	});
});

describe("formatChartDay", () => {
	it("names a date by its month and day", () => {
		expect(formatChartDay("2026-11-22")).toBe("Nov 22");
		expect(formatChartDay("2026-01-01")).toBe("Jan 1");
	});
});
