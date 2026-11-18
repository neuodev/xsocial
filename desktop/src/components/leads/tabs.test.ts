import { describe, expect, it } from "vitest";

import type { LeadCounts, Tier } from "@/api";
import {
	ALL,
	bandTabs,
	noneText,
	sameTab,
	type Tab,
	type TabData,
	tabDetail,
	tierTabs,
} from "@/components/leads/tabs";

const COUNTS: LeadCounts = {
	all: 1332,
	fresh: 1165,
	active: { all: 167, high: 10, medium: 49, other: 108 },
	quiet: { all: 0, high: 0, medium: 0, other: 0 },
	dormant: 0,
	leadsByTag: {},
	leadsByCompanyTag: {},
};

// Each tab as "Label count".
const shown = (tabs: TabData[]) => tabs.map((tab) => `${tab.label} ${tab.count}`);

describe("tierTabs", () => {
	it("has All, then a tab a tier in run order, each with its count", () => {
		expect(shown(tierTabs(COUNTS))).toEqual([
			"All 1332",
			"Fresh 1165",
			"Active 167",
			"Quiet 0",
			"Dormant 0",
		]);
	});

	it("has the same tabs without counts before they are counted", () => {
		expect(tierTabs(null).map((tab) => tab.count)).toEqual([null, null, null, null, null]);
	});
});

describe("bandTabs", () => {
	it("splits active and quiet by importance", () => {
		expect(shown(bandTabs(COUNTS, "active"))).toEqual([
			"All 167",
			"High 10",
			"Medium 49",
			"Other 108",
		]);
		expect(bandTabs(COUNTS, "quiet").at(1)?.tab).toEqual({ tier: "quiet", importance: "high" });
	});

	const unsplit: (Tier | null)[] = ["fresh", "dormant", null];
	it.each(unsplit)("does not split %s", (tier) => {
		expect(bandTabs(COUNTS, tier)).toEqual([]);
	});
});

describe("sameTab", () => {
	it("tells tabs apart by tier and band", () => {
		expect(sameTab(ALL, { tier: null, importance: null })).toBe(true);
		expect(
			sameTab({ tier: "active", importance: null }, { tier: "active", importance: "high" }),
		).toBe(false);
	});
});

describe("tabDetail", () => {
	const cases: [Tab, string][] = [
		[ALL, "Every lead."],
		[{ tier: "active", importance: null }, "Posted in the last 14 days."],
		[
			{ tier: "active", importance: "high" },
			"Posted in the last 14 days, with a post of high importance in the last 60 days.",
		],
	];
	it.each(cases)("says what %j holds", (tab, detail) => {
		expect(tabDetail(tab)).toBe(detail);
	});
});

describe("noneText", () => {
	const cases: [string, Tab, string][] = [
		["", ALL, "No leads yet."],
		["", { tier: "active", importance: null }, "No active leads."],
		["", { tier: "quiet", importance: "high" }, "No quiet leads with a high-importance post."],
		["omar", ALL, "No leads match “omar”."],
		["omar", { tier: "fresh", importance: null }, "No fresh leads match “omar”."],
	];
	it.each(cases)("with %j in %j says %j", (search, tab, text) => {
		expect(noneText(search, tab)).toBe(text);
	});
});
