import type { Post, Ref } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { byUrn, gathered, tally } from "@/panel/listed";

function post(urn: string, changes: Partial<Post> = {}): Post {
	return {
		urn,
		url: `https://www.linkedin.com/feed/update/${urn}/`,
		author: {
			name: "Recruitera",
			url: "https://www.linkedin.com/company/recruitera-ai",
			pictureUrl: "https://media.licdn.com/logo",
			headline: "5,818 followers",
		},
		context: null,
		text: "Explore Recruitera today!",
		media: [{ kind: "image", url: "https://media.licdn.com/photo", alt: null }],
		counts: { reactions: 6, comments: null, reposts: 1 },
		posted: { at: 1_792_000_000_000, precision: 86_400_000 },
		pageUrl: "https://www.linkedin.com/company/recruitera-ai/posts/",
		...changes,
	};
}

describe("tally", () => {
	it("says how many posts the page shows and how many of them are refs", () => {
		const posts = ["1", "2", "3"].map((id) => post(`urn:li:activity:${id}`));
		expect(tally(posts, new Set(["urn:li:activity:1", "urn:li:activity:3"]))).toBe(
			"3 posts on this page · 2 saved as refs",
		);
		expect(tally(posts.slice(0, 1), new Set(["urn:li:activity:1"]))).toBe(
			"1 post on this page · 1 saved as a ref",
		);
		// A ref the page does not show is not counted.
		expect(tally(posts.slice(0, 1), new Set(["urn:li:activity:9"]))).toBe(
			"1 post on this page · none saved yet",
		);
	});
});

describe("gathered", () => {
	it("keeps the posts read before in their order, then adds those shown for the first time", () => {
		const a = post("urn:li:activity:1");
		const b = post("urn:li:activity:2");
		const c = post("urn:li:activity:3");

		// Scrolled down: A is emptied out of sight, C loads.
		expect(gathered([a, b], [b, c]).map((one) => one.urn)).toEqual([
			"urn:li:activity:1",
			"urn:li:activity:2",
			"urn:li:activity:3",
		]);
		expect(gathered([], [c, a])).toEqual([c, a]);
	});

	it("takes what the page shows now, and keeps what it shows nothing of", () => {
		const kept = post("urn:li:activity:1");
		const read = post("urn:li:activity:1", {
			text: null,
			media: [],
			counts: { reactions: 9, comments: 2, reposts: null },
			posted: null,
		});

		const [now] = gathered([kept], [read]);

		expect(now?.text).toBe("Explore Recruitera today!");
		expect(now?.media).toEqual(kept.media);
		expect(now?.counts).toEqual({ reactions: 9, comments: 2, reposts: 1 });
		expect(now?.posted).toEqual(kept.posted);
	});
});

describe("byUrn", () => {
	it("keys the refs that are posts by their URN, and leaves out any that isn't", () => {
		const saved = (id: string, urn: string | null): Ref => ({
			id,
			kind: urn === null ? "text" : "linkedin-post",
			urn,
			url: null,
			assetId: null,
			file: null,
			source: null,
			author: { name: null, url: null, pictureUrl: null, headline: null },
			context: null,
			text: "Hire slowly.",
			media: [],
			counts: { reactions: null, comments: null, reposts: null },
			posted: null,
			title: null,
			site: null,
			imageUrl: null,
			pageLength: null,
			pageUrl: null,
			activityId: null,
			note: null,
			tags: [],
			savedBy: "jane",
			createdAt: 1,
			updatedAt: 1,
		});
		const post = saved("a", "urn:li:activity:1");
		expect(byUrn([post, saved("b", null)])).toEqual([["urn:li:activity:1", post]]);
	});
});
