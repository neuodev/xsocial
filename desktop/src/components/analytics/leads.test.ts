import { describe, expect, it } from "vitest";

import type { LeadsAnalytics } from "@/api";
import { average, respondedHelp, steps } from "@/components/analytics/leads";

type Week = LeadsAnalytics["weeks"][number];

function week(start: string, added: number): Week {
	return { start, added, removed: 0 };
}

describe("steps", () => {
	it("gives each step its share of the step above and its bar against the whole list", () => {
		const funnel = { listed: 1332, active: 167, engaged: 115, responded: 13 };

		const shown = steps(funnel, 30).map((step) => [step.label, step.share, step.width.toFixed(1)]);

		expect(shown).toEqual([
			["On your list", null, "100.0"],
			["Active", "13% of the step above", "12.5"],
			["You engaged", "69% of the step above", "8.6"],
			["Responded", "11% of the step above", "1.0"],
		]);
	});

	it("has no shares and no bars for an empty list", () => {
		const shown = steps({ listed: 0, active: 0, engaged: 0, responded: 0 }, 30);

		expect(shown.map((step) => [step.share, step.width])).toEqual([
			[null, 0],
			[null, 0],
			[null, 0],
			[null, 0],
		]);
	});

	it("says which days a step counts", () => {
		expect(steps({ listed: 1, active: 1, engaged: 0, responded: 0 }, 7).at(1)?.detail).toBe(
			"Of those, the ones that posted or commented in the last 7 days.",
		);
	});
});

describe("average", () => {
	it("averages the full weeks, leaving out this one, rounded to a whole lead", () => {
		const weeks = [week("2026-10-04", 280), week("2026-10-11", 743), week("2026-10-18", 326)];

		expect(average(weeks)).toEqual({ added: 512, over: "over 2 full weeks" });
	});

	it("says one full week in the singular", () => {
		expect(average([week("2026-10-11", 280), week("2026-10-18", 100)])).toEqual({
			added: 280,
			over: "over 1 full week",
		});
	});

	it("has no average before a full week", () => {
		expect(average([week("2026-10-18", 326)])).toEqual({ added: null, over: "after a full week" });
	});
});

describe("respondedHelp", () => {
	it("says how many were commented on and how many of them responded", () => {
		expect(respondedHelp({ commented: 48, responded: 13 }, 30)).toBe(
			"You commented on 48 leads in the last 30 days. 13 of them liked or replied to your comment.",
		);
		expect(respondedHelp({ commented: 1, responded: 0 }, 30)).toBe(
			"You commented on 1 lead in the last 30 days. 0 of them liked or replied to your comment.",
		);
	});

	it("says why there is nothing to show before any comment", () => {
		expect(respondedHelp({ commented: 0, responded: 0 }, 30)).toBe(
			"You haven't commented on any lead in the last 30 days, so no lead has had a comment to respond to yet.",
		);
	});
});
