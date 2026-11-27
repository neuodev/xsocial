import { describe, expect, it } from "vitest";

import { explainEmpty, tally } from "@/panel/notified";

describe("tally", () => {
	it.each([
		[1, 1, "1 notification answers your comments · on 1 lead activity"],
		[9, 4, "9 notifications answer your comments · on 4 lead activities"],
	])("%i notifications on %i activities → %s", (answers, activities, expected) => {
		expect(tally(answers, activities)).toBe(expected);
	});
});

describe("explainEmpty", () => {
	it("tells whether the page has notifications about the user's comments at all", () => {
		expect(explainEmpty(0)).toMatch(/^When someone reacts to or replies to your comments/);
		expect(explainEmpty(1)).toBe("1 notification answers your comments, not on a lead's activity.");
		expect(explainEmpty(3)).toBe(
			"3 notifications answer your comments, none on a lead's activity.",
		);
	});
});
