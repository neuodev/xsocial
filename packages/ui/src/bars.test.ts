import { describe, expect, it } from "vitest";

import { buildBarRows, type Column } from "@/bars";

const added: Column = { name: "Added", values: [280, 743], tone: "link" };
const removed: Column = { name: "Removed", values: [0, 4], tone: "error", below: true };

describe("buildBarRows", () => {
	it("puts each kind's count of a label under its key", () => {
		expect(buildBarRows(["Oct 5", "Oct 12"], [added])).toEqual([
			{ label: "Oct 5", b0: 280 },
			{ label: "Oct 12", b0: 743 },
		]);
	});

	it("hangs a kind below the zero line, with a count of 0 as 0, not -0", () => {
		const rows = buildBarRows(["Oct 5", "Oct 12"], [added, removed]);
		expect(rows).toEqual([
			{ label: "Oct 5", b0: 280, b1: 0 },
			{ label: "Oct 12", b0: 743, b1: -4 },
		]);
		expect(Object.is(rows.at(0)?.b1, 0)).toBe(true);
	});

	it("draws no bar for a label a kind has no count for", () => {
		expect(buildBarRows(["Oct 5", "Oct 12"], [{ ...added, values: [280] }])).toEqual([
			{ label: "Oct 5", b0: 280 },
			{ label: "Oct 12", b0: 0 },
		]);
	});
});
