import { describe, expect, it } from "vitest";

import type { ProfileSummary, Standing } from "@/api";
import {
	answeredText,
	archivedText,
	costText,
	ordinal,
	placeText,
	standingDetail,
	standingName,
	when,
} from "@/components/profile/sentences";
import { date } from "@/format";

function standing(tier: Standing["tier"], band: Standing["band"]): Standing {
	return { tier, band, place: 2, of: 1332, checkedAt: null, postedAt: null };
}

function summary(yourComments: number, answered: number): ProfileSummary {
	return {
		posts: 5,
		comments: 1,
		engaged: 3,
		yourComments,
		yourReactions: 2,
		yourReposts: 0,
		likes: answered,
		replies: 0,
		answered,
	};
}

describe("ordinal", () => {
	const cases: [number, string][] = [
		[1, "1st"],
		[2, "2nd"],
		[3, "3rd"],
		[4, "4th"],
		[11, "11th"],
		[12, "12th"],
		[13, "13th"],
		[22, "22nd"],
		[1332, "1,332nd"],
	];
	it.each(cases)("says %d as %j", (place, text) => {
		expect(ordinal(place)).toBe(text);
	});
});

describe("standingName", () => {
	const cases: [Standing, string][] = [
		[standing("active", "high"), "Active · high importance"],
		[standing("quiet", "other"), "Quiet · other importance"],
		[standing("fresh", "other"), "Fresh"],
		[standing("dormant", "other"), "Dormant"],
	];
	it.each(cases)("names %j %j", (given, name) => {
		expect(standingName(given)).toBe(name);
	});
});

describe("standingDetail", () => {
	it("says what an active lead's band means", () => {
		expect(standingDetail(standing("active", "high"))).toBe(
			"Posted in the last 14 days, with a post of high importance in the last 60 days.",
		);
	});

	it("says only the tier for a fresh or dormant lead", () => {
		expect(standingDetail(standing("dormant", "other"))).toBe(
			"Nothing for over 60 days, or never.",
		);
	});
});

describe("placeText", () => {
	it("says the place in the next run", () => {
		expect(placeText(standing("active", "high"))).toBe("2nd of 1,332 leads in the next run");
	});
});

describe("when", () => {
	it("says never for no time", () => {
		expect(when(null, "never checked")).toBe("never checked");
	});
});

describe("answeredText", () => {
	const cases: [ProfileSummary, string][] = [
		[summary(0, 0), "No engagement of yours they could respond to yet."],
		[summary(3, 0), "No response from them to your 3 comments yet."],
		[summary(3, 2), "They responded to 2 of your 3 comments."],
		[summary(1, 1), "They responded to your comment."],
	];
	it.each(cases)("says %j as %j", (given, text) => {
		expect(answeredText(given)).toBe(text);
	});
});

describe("costText", () => {
	const cases: [{ usd: number; checks: number }, string][] = [
		[{ usd: 0.12, checks: 40 }, "Checking them cost $0.12 over 40 checks."],
		[{ usd: 0.002, checks: 1 }, "Checking them cost $0.00 over 1 check."],
		[{ usd: 0, checks: 0 }, "No check of theirs has a cost from Apify yet."],
	];
	it.each(cases)("says %j as %j", (cost, text) => {
		expect(costText(cost)).toBe(text);
	});
});

describe("archivedText", () => {
	it("says when the lead was archived, and that no run checks them until unarchived", () => {
		const at = 1_791_450_000_000;
		expect(archivedText(at)).toBe(
			`Archived on ${date(at)}: no run checks them until you unarchive them.`,
		);
	});
});
