import { describe, expect, it } from "vitest";

import { countsLine } from "@/post";

describe("countsLine", () => {
	it("says the counts a post showed, in LinkedIn's order, one in the singular", () => {
		expect(countsLine({ reactions: 26, comments: 2, reposts: 2 })).toBe(
			"26 reactions · 2 comments · 2 reposts",
		);
		expect(countsLine({ reactions: 1, comments: null, reposts: 1 })).toBe("1 reaction · 1 repost");
		expect(countsLine({ reactions: null, comments: null, reposts: null })).toBeNull();
	});
});
