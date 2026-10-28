import { describe, expect, it } from "vitest";

import { barOf } from "@/editor/caret";

// A holder at (100, 200), 600px wide, as `barOf` takes it.
const holder = { left: 100, top: 200, width: 600 };

describe("barOf", () => {
	it("stands a line tall, centred on a caret box shorter than the line", () => {
		// (28 − 20) / 2 = 4 px above the box: 210 − 200 − 4 = 6.
		const caret = { left: 110, top: 210, height: 20 };
		expect(barOf({ caret, lineHeight: 28, holder })).toEqual({ left: 10, top: 6, height: 28 });
	});

	it("stands one line tall from the top of a box two lines tall (an empty line after a break)", () => {
		const caret = { left: 100, top: 200, height: 56 };
		expect(barOf({ caret, lineHeight: 28, holder })).toEqual({ left: 0, top: 0, height: 28 });
	});

	it("stays inside the holder at its right edge, an Arabic line's start", () => {
		// 700 − 100 = 600, past 600 − 2 = 598.
		const caret = { left: 700, top: 200, height: 28 };
		expect(barOf({ caret, lineHeight: 28, holder })).toEqual({ left: 598, top: 0, height: 28 });
	});

	it("stays inside the holder at its left edge", () => {
		const caret = { left: 99, top: 200, height: 28 };
		expect(barOf({ caret, lineHeight: 28, holder }).left).toBe(0);
	});

	it("takes the caret box's height when the line's is unknown", () => {
		const caret = { left: 120, top: 200, height: 20 };
		expect(barOf({ caret, lineHeight: null, holder })).toEqual({ left: 20, top: 0, height: 20 });
	});
});
