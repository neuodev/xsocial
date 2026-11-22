import { SubjectTagIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { LeadCounts } from "@/api";
import {
	bandChoices,
	type Choice,
	filtersDetail,
	type LeadFilters,
	NO_FILTERS,
	noneText,
	standingText,
	statusOf,
	tierChoices,
} from "@/components/leads/criteria";

const COUNTS: LeadCounts = {
	all: 1332,
	fresh: 1165,
	active: { all: 167, high: 10, medium: 49, other: 108 },
	quiet: { all: 0, high: 0, medium: 0, other: 0 },
	dormant: 0,
};

/** Each choice as "Label count". */
const shown = <T>(choices: Choice<T>[]) =>
	choices.map((choice) => `${choice.label} ${choice.count}`);

/** The filters with only `changed` set: filtered({ tiers: ["active"] }). */
const filtered = (changed: Partial<LeadFilters>): LeadFilters => ({ ...NO_FILTERS, ...changed });

/** A filter by the lead tag Champion. */
const CHAMPION = filtered({ leadTags: [SubjectTagIdSchema.parse("champion")] });

describe("tierChoices", () => {
	it("has a choice a tier in run order, each with its count", () => {
		expect(shown(tierChoices(COUNTS))).toEqual([
			"Fresh 1165",
			"Active 167",
			"Quiet 0",
			"Dormant 0",
		]);
	});

	it("has the same choices without counts before they are counted", () => {
		expect(tierChoices(null).map((choice) => choice.count)).toEqual([null, null, null, null]);
	});
});

describe("bandChoices", () => {
	it("counts each band in the tiers ticked", () => {
		expect(shown(bandChoices(COUNTS, ["active"]))).toEqual(["High 10", "Medium 49", "Other 108"]);
	});

	it("counts fresh and dormant leads as Other, in every tier when none is ticked", () => {
		expect(shown(bandChoices(COUNTS, ["active", "fresh"]))).toEqual([
			"High 10",
			"Medium 49",
			"Other 1273",
		]);
		expect(shown(bandChoices(COUNTS, []))).toEqual(["High 10", "Medium 49", "Other 1273"]);
	});
});

describe("statusOf", () => {
	const cases: [string[], boolean, { archived: boolean; tiers: string[] }][] = [
		[["active", "quiet"], false, { archived: false, tiers: ["active", "quiet"] }],
		[["active", "archived"], false, { archived: true, tiers: [] }],
		[["archived", "fresh"], true, { archived: false, tiers: ["fresh"] }],
		[[], true, { archived: false, tiers: [] }],
	];
	it.each(cases)("ticking %j, archived %j before, gives %j", (ticked, archived, status) => {
		expect(statusOf(ticked, archived)).toEqual(status);
	});
});

describe("standingText", () => {
	it("says a tier and band, either left out", () => {
		expect(standingText("active", "high")).toBe(
			"Posted in the last 14 days, with a post of high importance in the last 60 days",
		);
		expect(standingText(null, null)).toBe("Every lead");
		expect(standingText(null, "other")).toBe(
			"Every lead, with no post of high or medium importance in the last 60 days",
		);
	});
});

describe("filtersDetail", () => {
	const cases: [LeadFilters, string][] = [
		[NO_FILTERS, "Every lead."],
		[filtered({ tiers: ["active"] }), "Posted in the last 14 days."],
		[
			filtered({ tiers: ["active"], importance: ["high"] }),
			"Posted in the last 14 days, with a post of high importance in the last 60 days.",
		],
		[filtered({ tiers: ["active", "quiet"] }), "Matching the filters."],
		[CHAMPION, "Matching the filters."],
	];
	it.each(cases)("says what %j keeps", (filters, detail) => {
		expect(filtersDetail(filters)).toBe(detail);
	});
});

describe("noneText", () => {
	const cases: [string, LeadFilters, string][] = [
		["", NO_FILTERS, "No leads yet."],
		["", filtered({ tiers: ["active"] }), "No active leads."],
		[
			"",
			filtered({ tiers: ["quiet"], importance: ["high"] }),
			"No quiet leads with a high-importance post.",
		],
		["omar", NO_FILTERS, "No leads match “omar”."],
		["omar", filtered({ tiers: ["fresh"] }), "No fresh leads match “omar”."],
		["", CHAMPION, "No leads match the filters."],
		["omar", CHAMPION, "No leads match “omar” and the filters."],
	];
	it.each(cases)("with %j and %j says %j", (search, filters, text) => {
		expect(noneText(search, filters)).toBe(text);
	});
});
