import { describe, expect, it } from "vitest";

import { barOf, edgeOf, readsRtl } from "@/editor/caret";

describe("edgeOf", () => {
	// Measured in WebKit: the last letter of "السلام عليكم", and of "Hello".
	const meem = { box: { left: 440, top: 41, height: 23 }, right: 455, rtl: true };
	const o = { box: { left: 77, top: 65, height: 23 }, right: 84, rtl: false };

	it("stands after an Arabic letter on its left, after an English one on its right", () => {
		expect(edgeOf(meem, "trailing")).toBe(440);
		expect(edgeOf(o, "trailing")).toBe(84);
	});

	it("stands before an Arabic letter on its right, before an English one on its left", () => {
		expect(edgeOf(meem, "leading")).toBe(455);
		expect(edgeOf(o, "leading")).toBe(77);
	});
});

describe("readsRtl", () => {
	it("reads a space at an Arabic line's end right to left, an English line's left to right", () => {
		expect(readsRtl("عليكم ", 5, true)).toBe(true);
		expect(readsRtl("Hello ", 5, false)).toBe(false);
	});

	it("reads a space between two English words in an Arabic line left to right", () => {
		expect(readsRtl("قال Hello you", 9, true)).toBe(false);
	});

	it("reads a space between scripts as its line does", () => {
		expect(readsRtl("قال Hello", 3, true)).toBe(true);
		expect(readsRtl("Hi عليكم", 2, false)).toBe(false);
	});

	it("reads a letter by its own script, whatever the line", () => {
		expect(readsRtl("عليكم", 4, false)).toBe(true);
		expect(readsRtl("Hello", 4, true)).toBe(false);
	});

	it("reads punctuation after Arabic, at the line's end, right to left", () => {
		expect(readsRtl("عليكم.", 5, true)).toBe(true);
	});
});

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
