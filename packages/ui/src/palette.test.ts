import { describe, expect, it } from "vitest";

import { stepped } from "@/palette";

describe("stepped", () => {
	it("moves the highlight, round past either end", () => {
		expect(stepped(0, 5, 1)).toBe(1);
		expect(stepped(4, 5, 1)).toBe(0);
		expect(stepped(0, 5, -1)).toBe(4);
		expect(stepped(2, 5, -1)).toBe(1);
	});

	it("stays put in an empty list", () => {
		expect(stepped(0, 0, 1)).toBe(0);
	});
});
