import { describe, expect, it } from "vitest";

import {
	changed,
	EMPTY_STRATEGY,
	numberText,
	removed,
	replaced,
	textOf,
	toggled,
	typed,
	wholeOf,
	withWord,
} from "@/components/content/strategy/form";

describe("the strategy's form", () => {
	it("replaces and removes an item of a list", () => {
		expect(replaced(["a", "b", "c"], 1, "x")).toEqual(["a", "x", "c"]);
		expect(replaced(["a"], 3, "x")).toEqual(["a"]);
		expect(removed(["a", "b", "c"], 1)).toEqual(["a", "c"]);
	});

	it("keeps a blank text as none, and shows none as blank", () => {
		expect(typed("  ")).toBeNull();
		expect(typed("Lead")).toBe("Lead");
		expect(textOf(null)).toBe("");
	});

	it("keeps only whole numbers", () => {
		expect(wholeOf("40")).toBe(40);
		expect(wholeOf("")).toBeNull();
		expect(wholeOf("4.5")).toBeNull();
		expect(wholeOf("abc")).toBeNull();
		expect(numberText(null)).toBe("");
		expect(numberText(3)).toBe("3");
	});

	it("toggles a value in a list", () => {
		expect(toggled(["text", "pdf"], "pdf")).toEqual(["text"]);
		expect(toggled(["text"], "image")).toEqual(["text", "image"]);
	});

	it("adds a word once, trimmed, whatever its case", () => {
		expect(withWord(["game-changer"], " Delve ")).toEqual(["game-changer", "Delve"]);
		expect(withWord(["game-changer"], "Game-Changer")).toEqual(["game-changer"]);
		expect(withWord(["game-changer"], "  ")).toEqual(["game-changer"]);
	});

	it("tells an edit from what is saved by value", () => {
		const edited = { ...EMPTY_STRATEGY, goals: [{ what: "Demos", measure: null }] };

		expect(changed(EMPTY_STRATEGY, { ...EMPTY_STRATEGY })).toBe(false);
		expect(changed(EMPTY_STRATEGY, edited)).toBe(true);
	});
});
