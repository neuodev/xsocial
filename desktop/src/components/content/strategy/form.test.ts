import { describe, expect, it } from "vitest";

import {
	changed,
	EMPTY_MEMBER_STRATEGY,
	EMPTY_STRATEGY,
	newPillar,
	numberText,
	removed,
	replaced,
	textOf,
	toggled,
	typed,
	wholeOf,
	withoutBlankMemberRows,
	withoutBlankRows,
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

	it("drops the rows left blank before saving, and keeps the half filled ones", () => {
		const edited = {
			...EMPTY_STRATEGY,
			positioning: {
				...EMPTY_STRATEGY.positioning,
				differentiators: [
					{ attribute: "files itself", value: "no month-end trip" },
					{ attribute: "", value: " " },
					{ attribute: "runs in Arabic", value: "" },
				],
			},
			pillars: [newPillar(), { ...newPillar(), share: 40 }],
		};

		const saved = withoutBlankRows(edited);

		expect(saved.positioning.differentiators).toEqual([
			{ attribute: "files itself", value: "no month-end trip" },
			{ attribute: "runs in Arabic", value: "" },
		]);
		expect(saved.pillars.map((pillar) => pillar.share)).toEqual([40]);
	});

	it("keeps a member's picks of the org's pillars, with or without a share", () => {
		const edited = {
			...EMPTY_MEMBER_STRATEGY,
			expertise: ["payroll", "  "],
			orgPillars: [{ id: "fear", share: null }],
		};

		const saved = withoutBlankMemberRows(edited);

		expect(saved.expertise).toEqual(["payroll"]);
		expect(saved.orgPillars).toEqual([{ id: "fear", share: null }]);
	});
});
