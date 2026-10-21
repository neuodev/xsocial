import { describe, expect, it } from "vitest";

import type { Report } from "@/api";
import { findings, summary } from "@/components/runs/report";

function report(counts: Partial<Report>): Report {
	return {
		planned: null,
		checked: 0,
		notReached: null,
		failed: 0,
		found: 0,
		added: 0,
		costUsd: 0,
		tiers: [],
		news: [],
		...counts,
	};
}

describe("summary", () => {
	it("says how far the budget went", () => {
		expect(summary(report({ planned: 1272, checked: 252, notReached: 1020 }))).toBe(
			"Checked 252 of 1,272 leads; its budget ran out before the other 1,020.",
		);
	});

	it("says when every lead was checked", () => {
		expect(summary(report({ planned: 40, checked: 40, notReached: 0 }))).toBe(
			"Checked all 40 leads.",
		);
	});

	it("says when the budget was too small for even the first lead", () => {
		expect(summary(report({ planned: 40, checked: 0, notReached: 40 }))).toBe(
			"Checked none of the 40 leads: the budget per run is less than the first one can cost.",
		);
	});

	it("counts the checks alone for the runs before", () => {
		expect(summary(report({ checked: 1017 }))).toBe("Checked 1,017 leads.");
	});
});

describe("findings", () => {
	it("says what was new, from how many leads, found and cost", () => {
		const news = [
			{ leadId: "jane", added: 3 },
			{ leadId: "omar", added: 1 },
		];

		expect(findings(report({ added: 4, found: 6, costUsd: 0.31, news }))).toBe(
			"4 new from 2 leads · 6 found · $0.31",
		);
		expect(findings(report({ costUsd: 0.25 }))).toBe("Nothing new · 0 found · $0.25");
	});
});
