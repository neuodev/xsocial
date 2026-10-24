import { describe, expect, it } from "vitest";

import { piePath, shareOf } from "@/components/content/ring";

describe("shareOf", () => {
	it("says how far along the board a lane stands", () => {
		expect(shareOf(0, 4)).toBe(0);
		expect(shareOf(1, 4)).toBeCloseTo(1 / 3);
		expect(shareOf(3, 4)).toBe(1);
		expect(shareOf(0, 1)).toBe(0);
	});
});

describe("piePath", () => {
	it("fills nothing, a part clockwise from the top, or the whole circle", () => {
		expect(piePath(0)).toBeNull();
		expect(piePath(0.25)).toBe("M 8 8 L 8 4.5 A 3.5 3.5 0 0 1 11.5 8 Z");
		expect(piePath(0.75)).toBe("M 8 8 L 8 4.5 A 3.5 3.5 0 1 1 4.5 8 Z");
		expect(piePath(1)).toBe("M 8 4.5 A 3.5 3.5 0 1 1 8 11.5 A 3.5 3.5 0 1 1 8 4.5 Z");
	});
});
