import { describe, expect, it } from "vitest";

import { mapped } from "@/live/plain";

describe("mapped", () => {
	it("moves the caret on by what another member put in before it", () => {
		expect(mapped([{ insert: "xy" }], 2)).toBe(4);
		expect(mapped([{ retain: 1 }, { insert: "x" }], 2)).toBe(3);
	});

	it("moves it back by what was taken out before it, never past where the cut began", () => {
		expect(mapped([{ delete: 1 }], 2)).toBe(1);
		expect(mapped([{ retain: 1 }, { delete: 5 }], 3)).toBe(1);
	});

	it("leaves it where it is for what changed after it, or right at it", () => {
		expect(mapped([{ retain: 3 }, { insert: "z" }], 2)).toBe(2);
		expect(mapped([{ retain: 2 }, { insert: "z" }], 2)).toBe(2);
		expect(mapped([{ retain: 4 }, { delete: 1 }], 2)).toBe(2);
	});
});
