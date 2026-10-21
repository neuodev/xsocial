import { describe, expect, it } from "vitest";

import type { LeadsAnalytics } from "@/api";
import { average, funnelFlow, respondedHelp, tiersHelp } from "@/components/analytics/leads";

type Week = LeadsAnalytics["weeks"][number];

function week(start: string, added: number): Week {
	return { start, added, removed: 0 };
}

// The flow's bands as "from → to value".
function bands(funnel: LeadsAnalytics["funnel"]): string[] {
	const { nodes, links } = funnelFlow(funnel);
	return links.map(
		(link) => `${nodes.at(link.source)?.name} → ${nodes.at(link.target)?.name} ${link.value}`,
	);
}

describe("funnelFlow", () => {
	it("splits each step into the leads that go on and those that stop there", () => {
		expect(bands({ listed: 1332, active: 167, engaged: 115, responded: 14 })).toEqual([
			"On your list → Had an activity 167",
			"On your list → No activity 1165",
			"Had an activity → Engaged 115",
			"Had an activity → Not engaged 52",
			"Engaged → Responded 14",
			"Engaged → No response 101",
		]);
	});

	it("puts each block in its stage, and titles every stage", () => {
		const { stages, nodes } = funnelFlow({ listed: 10, active: 4, engaged: 2, responded: 1 });

		expect(stages).toEqual(["Your list", "Their activity", "Your engagement", "Their response"]);
		expect(nodes.map((node) => [node.name, node.stage])).toEqual([
			["On your list", 0],
			["Had an activity", 1],
			["No activity", 1],
			["Engaged", 2],
			["Not engaged", 2],
			["Responded", 3],
			["No response", 3],
		]);
	});

	it("leaves out what no lead reached, and the stages after", () => {
		const { stages, nodes } = funnelFlow({ listed: 5, active: 0, engaged: 0, responded: 0 });

		expect(nodes.map((node) => node.name)).toEqual(["On your list", "No activity"]);
		expect(stages).toEqual(["Your list", "Their activity"]);
	});

	it("draws nothing for an empty list", () => {
		expect(funnelFlow({ listed: 0, active: 0, engaged: 0, responded: 0 })).toEqual({
			stages: [],
			nodes: [],
			links: [],
		});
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

describe("tiersHelp", () => {
	it("says how many of the list posted in the last 14 days", () => {
		expect(tiersHelp({ fresh: 0, active: 167, quiet: 30, dormant: 1397 })).toBe(
			"Of the 1,594 leads on your list, 167 posted in the last 14 days.",
		);
	});

	it("adds the leads never checked, when there are some", () => {
		expect(tiersHelp({ fresh: 12, active: 167, quiet: 30, dormant: 1385 })).toBe(
			"Of the 1,594 leads on your list, 167 posted in the last 14 days. 12 haven't been checked yet.",
		);
		expect(tiersHelp({ fresh: 1, active: 0, quiet: 0, dormant: 0 })).toBe(
			"Of the 1 lead on your list, 0 posted in the last 14 days. 1 hasn't been checked yet.",
		);
	});

	it("says so for an empty list", () => {
		expect(tiersHelp({ fresh: 0, active: 0, quiet: 0, dormant: 0 })).toBe(
			"You have no leads on your list yet.",
		);
	});
});
