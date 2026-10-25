import { describe, expect, it } from "vitest";

import { dragged, keyed, MAX_WIDTH, MIN_WIDTH, widthWithin } from "@/agent/dock";

describe("widthWithin", () => {
	it("keeps a width between the narrowest and the widest a window leaves", () => {
		expect(widthWithin(500, 1440)).toBe(500);
		expect(widthWithin(200, 1440)).toBe(MIN_WIDTH);
		expect(widthWithin(1000, 1440)).toBe(MAX_WIDTH);
		expect(widthWithin(700, 1000)).toBe(600);
	});

	it("keeps the narrowest in a window too small for both", () => {
		expect(widthWithin(400, 400)).toBe(MIN_WIDTH);
	});
});

describe("dragged", () => {
	it("widens as the left edge moves left, narrows as it moves right", () => {
		expect(dragged({ was: 416, from: 1000, to: 900 })).toBe(516);
		expect(dragged({ was: 416, from: 1000, to: 1100 })).toBe(316);
	});
});

describe("keyed", () => {
	it("moves the edge a step on ← and →, and leaves other keys", () => {
		expect(keyed(416, "ArrowLeft")).toBe(432);
		expect(keyed(416, "ArrowRight")).toBe(400);
		expect(keyed(416, "Enter")).toBeNull();
	});
});
