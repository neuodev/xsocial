import { describe, expect, it } from "vitest";

import { percentOf } from "@/progress";

describe("percentOf", () => {
	it("floors a share to the whole percent done, never claiming more", () => {
		expect(percentOf(0.643)).toBe(64);
		expect(percentOf(0.999)).toBe(99);
		expect(percentOf(1)).toBe(100);
	});

	it("keeps a share outside 0–1, or not a number, within 0–100", () => {
		expect(percentOf(1.2)).toBe(100);
		expect(percentOf(-0.1)).toBe(0);
		expect(percentOf(Number.NaN)).toBe(0);
	});
});
