import { describe, expect, it } from "vitest";

import { percentOf } from "@/components/issues/projects/progress";

describe("percentOf", () => {
	it("rounds down, so only every issue done is 100%", () => {
		expect(percentOf({ done: 3, total: 8 })).toBe(37);
		expect(percentOf({ done: 7, total: 8 })).toBe(87);
		expect(percentOf({ done: 8, total: 8 })).toBe(100);
	});

	it("is 0 with no issues", () => {
		expect(percentOf({ done: 0, total: 0 })).toBe(0);
	});
});
