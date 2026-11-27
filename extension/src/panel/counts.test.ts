import type { MemberVisits, VisitCountsOfKind } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	addPendingOpens,
	chooseHint,
	describeAgainstLimit,
	describeKinds,
	describeOverLimit,
	describePartCount,
	formatCount,
	isOverDayLimit,
	listBreakdown,
	listEngagementBreakdown,
	listPeriodTotals,
} from "@/panel/counts";

/** Builds the counts of one kind and source, `day` of them today and as many in the week and month. */
function countKind(
	kind: VisitCountsOfKind["kind"],
	source: VisitCountsOfKind["source"],
	day: number,
): VisitCountsOfKind {
	return { kind, source, day, week: day, month: day };
}

/** Sara's visits: on Premium, 90 of Xsocial's and 44 of her own profiles today, all calm. */
function buildSarasVisits(): MemberVisits {
	return {
		plan: "premium",
		profiles: {
			day: { xsocial: 90, own: 44 },
			week: { xsocial: 400, own: 212 },
			month: { xsocial: 1500, own: 640 },
		},
		limits: { day: 200, week: 1000, month: 3400 },
		levels: { day: "calm", week: "calm", month: "calm", worst: "calm" },
		byKind: [
			countKind("profile", "xsocial", 90),
			countKind("post", "xsocial", 1),
			countKind("profile", "own", 44),
			countKind("search", "own", 12),
			countKind("other", "own", 80),
			countKind("feed", "own", 0),
		],
		days: [],
		engagements: {
			day: { comments: 4, reactions: 12 },
			week: { comments: 18, reactions: 60 },
			month: { comments: 41, reactions: 130 },
		},
	};
}

describe("listPeriodTotals", () => {
	it("says the week's and the month's profiles against their limits", () => {
		expect(listPeriodTotals(buildSarasVisits())).toEqual([
			"Last 7 days: 612 / 1,000 profiles",
			"Last 30 days: 2,140 / 3,400 profiles",
		]);
	});
});

describe("describePartCount", () => {
	it("names one and many, the thousands grouped", () => {
		expect(describePartCount("comments", 1)).toBe("1 comment");
		expect(describePartCount("comments", 0)).toBe("0 comments");
		expect(describePartCount("reactions", 1240)).toBe("1,240 reactions");
	});
});

describe("listEngagementBreakdown", () => {
	it("says each period's comments and reactions", () => {
		expect(listEngagementBreakdown(buildSarasVisits().engagements)).toEqual([
			"Last 24 hours: 4 comments, 12 reactions",
			"Last 7 days: 18 comments, 60 reactions",
			"Last 30 days: 41 comments, 130 reactions",
		]);
	});
});

describe("formatCount", () => {
	it("groups thousands", () => {
		expect(formatCount(2140)).toBe("2,140");
		expect(formatCount(7)).toBe("7");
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

describe("describeKinds", () => {
	it("lists today's kinds of one source, the most first, one or many", () => {
		const byKind = buildSarasVisits().byKind;

		expect(describeKinds(byKind, "xsocial")).toBe("90 profiles, 1 post");
		expect(describeKinds(byKind, "own")).toBe("80 other pages, 44 profiles, 12 searches");
	});

	it("says nothing yet for none today", () => {
		expect(describeKinds([countKind("feed", "own", 0)], "own")).toBe("nothing yet");
	});
});

describe("chooseHint", () => {
	it("says nothing while all is calm", () => {
		expect(chooseHint(buildSarasVisits())).toBeNull();
	});

	it("warns for the shortest period near or over", () => {
		const visits = buildSarasVisits();
		visits.levels = { day: "near", week: "over", month: "calm", worst: "over" };

		expect(chooseHint(visits)).toBe("LinkedIn may warn you: view fewer profiles until tomorrow.");
	});
});

describe("listBreakdown", () => {
	it("lists Xsocial's, then the member's own", () => {
		expect(listBreakdown(buildSarasVisits())).toEqual([
			"Xsocial: 90 profiles, 1 post",
			"You: 80 other pages, 44 profiles, 12 searches",
		]);
	});
});

describe("addPendingOpens", () => {
	it("adds the pending opens to Xsocial's profiles of every period", () => {
		const profiles = addPendingOpens(buildSarasVisits(), 2).profiles;

		expect(profiles.day).toEqual({ xsocial: 92, own: 44 });
		expect(profiles.week).toEqual({ xsocial: 402, own: 212 });
		expect(profiles.month).toEqual({ xsocial: 1502, own: 640 });
	});
});

describe("isOverDayLimit", () => {
	it("is at the limit once the day's profiles and the pending opens reach it", () => {
		const visits = buildSarasVisits();
		visits.profiles.day = { xsocial: 150, own: 49 };

		expect(isOverDayLimit(visits, 0)).toBe(false);
		expect(isOverDayLimit(visits, 1)).toBe(true);
	});

	it("never is with no daily limit", () => {
		const visits = buildSarasVisits();
		visits.limits.day = null;

		expect(isOverDayLimit(visits, 500)).toBe(false);
	});
});

describe("describeOverLimit", () => {
	it("says how far over the plan's limit the account is", () => {
		const visits = buildSarasVisits();
		visits.profiles.day = { xsocial: 150, own: 50 };

		expect(describeOverLimit(visits, 0)).toBe(
			"Your account viewed 200 profiles today, reaching Premium's limit of 200. Open anyway?",
		);
		expect(describeOverLimit(visits, 1)).toBe(
			"Your account viewed 201 profiles today, over Premium's limit of 200. Open anyway?",
		);
	});

	it("names Free while the plan isn't known, and nothing with no daily limit", () => {
		const visits = buildSarasVisits();
		visits.plan = null;
		visits.profiles.day = { xsocial: 1500, own: 0 };

		expect(describeOverLimit(visits, 0)).toBe(
			"Your account viewed 1,500 profiles today, over Free's limit of 200. Open anyway?",
		);
		visits.limits.day = null;
		expect(describeOverLimit(visits, 0)).toBeNull();
	});
});
