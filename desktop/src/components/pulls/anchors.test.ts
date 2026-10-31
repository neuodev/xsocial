import { describe, expect, it } from "vitest";

import { relocated } from "@/components/pulls/anchors";

// Texts by their lines: lines("a", "b") → "a\nb".
function lines(...each: string[]): string {
	return each.join("\n");
}

describe("relocated", () => {
	it("finds lines that moved, line for line", () => {
		const before = lines("a", "b", "c");
		expect(relocated(before, lines("x", "y", "a", "b", "c"), { startLine: 2, endLine: 3 })).toEqual(
			{
				startLine: 4,
				endLine: 5,
			},
		);
	});

	it("takes the place nearest where they were, of two", () => {
		const before = lines("a", "b", "c");
		const after = lines("a", "z", "b", "w", "w", "b");
		expect(relocated(before, after, { startLine: 2, endLine: 2 })).toEqual({
			startLine: 3,
			endLine: 3,
		});
	});

	it("leaves the spaces at a line's end aside", () => {
		expect(
			relocated(lines("a", "b  "), lines("z", "a", "b"), { startLine: 2, endLine: 2 }),
		).toEqual({
			startLine: 3,
			endLine: 3,
		});
	});

	it("finds none for lines changed, gone, or only blank", () => {
		expect(
			relocated(lines("a", "b", "c"), lines("a", "B", "c"), { startLine: 2, endLine: 3 }),
		).toBeNull();
		expect(relocated(lines("a", "", "c"), lines("", "x"), { startLine: 2, endLine: 2 })).toBeNull();
		expect(relocated(lines("a"), lines("a"), { startLine: 5, endLine: 6 })).toBeNull();
	});
});
