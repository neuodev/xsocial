import { describe, expect, it } from "vitest";

import type { Metrics, PostMetrics } from "@/api";
import { followersOf, reasonOf, totalsOf, wordsOf } from "@/components/content/drafts/figures";

const NONE: Metrics = {
	impressions: null,
	reach: null,
	reactions: null,
	comments: null,
	reposts: null,
	quotes: null,
	saves: null,
};

function post(changes: Partial<PostMetrics>): PostMetrics {
	return {
		channel: "linkedin-jane",
		platform: "linkedin",
		link: null,
		metrics: null,
		unmeasured: null,
		...changes,
	};
}

describe("totalsOf", () => {
	it("adds each figure over the posts that count it", () => {
		const totals = totalsOf([
			post({ metrics: { ...NONE, impressions: 1200, reactions: 36 } }),
			post({ platform: "bluesky", metrics: { ...NONE, reactions: 42, comments: 3 } }),
			post({ platform: "twitter", unmeasured: "unreported" }),
		]);
		expect(totals).toEqual({ impressions: 1200, reactions: 78, comments: 3 });
	});

	it("leaves a figure no post counts as none, never 0", () => {
		expect(totalsOf([post({ unmeasured: "plan" })])).toEqual({
			impressions: null,
			reactions: null,
			comments: null,
		});
		expect(totalsOf([post({ metrics: { ...NONE, comments: 0 } })]).comments).toBe(0);
	});
});

describe("wordsOf", () => {
	it("says each figure counted, its thousands grouped, one in the singular", () => {
		expect(wordsOf({ ...NONE, impressions: 1240, reach: 800, reactions: 36, comments: 1 })).toEqual(
			["1,240 impressions", "800 reached", "36 reactions", "1 comment"],
		);
		expect(wordsOf(NONE)).toEqual([]);
	});
});

describe("reasonOf", () => {
	it("says why a post has no figures, by its platform's name", () => {
		expect(reasonOf(post({ platform: "twitter", unmeasured: "unreported" }), "X")).toBe(
			"Publora reports no figures for X",
		);
		expect(reasonOf(post({ unmeasured: "not-out" }), "LinkedIn")).toBe("Not out yet");
		expect(reasonOf(post({ unmeasured: "plan" }), "LinkedIn")).toBe(
			"Your Publora plan has no analytics",
		);
		expect(reasonOf(post({ metrics: NONE }), "LinkedIn")).toBeNull();
	});
});

describe("followersOf", () => {
	it("groups the thousands, one in the singular", () => {
		expect(followersOf(1)).toBe("1 follower");
		expect(followersOf(1234)).toBe("1,234 followers");
	});
});
