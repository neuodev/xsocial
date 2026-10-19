import { describe, expect, it } from "vitest";

import { tally, whenViewed } from "@/panel/viewed";

describe("tally", () => {
	it.each([
		[9, 1, "9 viewers on this page · 1 of them your lead"],
		[9, 2, "9 viewers on this page · 2 of them your leads"],
		[1, 0, "1 viewer on this page · not one of your leads"],
	])("%i viewers, %i leads → %s", (viewers, leads, expected) => {
		expect(tally(viewers, leads)).toBe(expected);
	});
});

describe("whenViewed", () => {
	const MINUTE = 60 * 1000;
	const ago = () => "3 days ago";

	it("says a time LinkedIn rounded to the hour or more is about then", () => {
		expect(whenViewed({ viewedAt: 1, precision: 24 * 60 * MINUTE }, ago)).toBe("about 3 days ago");
		expect(whenViewed({ viewedAt: 1, precision: 60 * MINUTE }, ago)).toBe("about 3 days ago");
		expect(whenViewed({ viewedAt: 1, precision: MINUTE }, ago)).toBe("3 days ago");
	});
});
