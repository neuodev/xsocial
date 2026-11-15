import { describe, expect, it } from "vitest";

import { dragged, keyed, MAX_WIDTH, MIN_WIDTH, widthWithin } from "@/components/browser/width";

describe("widthWithin", () => {
	it("keeps a width within its bounds, in whole pixels", () => {
		expect(widthWithin(400)).toBe(400);
		expect(widthWithin(200)).toBe(MIN_WIDTH);
		expect(widthWithin(900)).toBe(MAX_WIDTH);
		expect(widthWithin(400.6)).toBe(401);
	});
});

describe("dragged", () => {
	it("widens as the edge moves left, and narrows as it moves right", () => {
		expect(dragged({ was: 360, from: 1000, to: 900 })).toBe(460);
		expect(dragged({ was: 360, from: 1000, to: 1020 })).toBe(340);
	});

	it("stops at the bounds", () => {
		expect(dragged({ was: 360, from: 1000, to: 1100 })).toBe(MIN_WIDTH);
		expect(dragged({ was: 360, from: 1000, to: 0 })).toBe(MAX_WIDTH);
	});
});

describe("keyed", () => {
	it("widens on ←, narrows on →, and leaves other keys alone", () => {
		expect(keyed(360, "ArrowLeft")).toBe(376);
		expect(keyed(360, "ArrowRight")).toBe(344);
		expect(keyed(360, "Enter")).toBeNull();
	});

	it("stops at the bounds", () => {
		expect(keyed(MAX_WIDTH, "ArrowLeft")).toBe(MAX_WIDTH);
		expect(keyed(MIN_WIDTH, "ArrowRight")).toBe(MIN_WIDTH);
	});
});
