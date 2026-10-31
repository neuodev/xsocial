import type { PatchLine } from "@xsocial/ui";
import { describe, expect, it } from "vitest";

import {
	dragged,
	isSelected,
	linesSaid,
	pressed,
	rangeOf,
	type Selection,
	spanOf,
} from "@/components/pulls/selection";

function line(kind: PatchLine["kind"], before: number | null, after: number | null): PatchLine {
	return { kind, text: "x", before, after, change: null };
}

const held: Selection = { path: "a.ts", anchor: 7, head: 3, dragging: true };

describe("selection", () => {
	it("covers from its anchor to its head, either above the other", () => {
		expect(rangeOf(held)).toEqual({ from: 3, to: 7 });
		expect(isSelected(held, "a.ts", 5)).toBe(true);
		expect(isSelected(held, "a.ts", 8)).toBe(false);
		expect(isSelected(held, "b.ts", 5)).toBe(false);
		expect(isSelected(null, "a.ts", 5)).toBe(false);
	});

	it("begins on a press, stretched by shift in the same file", () => {
		const one = { path: "a.ts", anchor: 3, head: 3, dragging: false };
		expect(pressed({ selection: null, path: "a.ts", ordinal: 5, shift: false })).toEqual({
			path: "a.ts",
			anchor: 5,
			head: 5,
			dragging: true,
		});
		expect(pressed({ selection: one, path: "a.ts", ordinal: 8, shift: true })).toEqual({
			...one,
			head: 8,
			dragging: true,
		});
		expect(pressed({ selection: one, path: "b.ts", ordinal: 8, shift: true }).anchor).toBe(8);
	});

	it("stretches while held over the same file only", () => {
		expect(dragged(held, "a.ts", 9)?.head).toBe(9);
		expect(dragged(held, "b.ts", 9)).toBe(held);
		expect(dragged({ ...held, dragging: false }, "a.ts", 9)?.head).toBe(3);
		expect(dragged(null, "a.ts", 9)).toBeNull();
	});

	it("keeps the lines after the change when any is there, else those taken out", () => {
		const mixed = [
			line("same", 10, 10),
			line("removed", 11, null),
			line("added", null, 11),
			line("added", null, 12),
		];
		expect(spanOf(mixed)).toEqual({ side: "head", startLine: 10, endLine: 12 });
		expect(spanOf([line("removed", 4, null), line("removed", 5, null)])).toEqual({
			side: "base",
			startLine: 4,
			endLine: 5,
		});
		expect(spanOf([])).toBeNull();
	});

	it("says its lines as a thread does", () => {
		expect(linesSaid({ side: "head", startLine: 40, endLine: 42 })).toBe("lines 40–42");
		expect(linesSaid({ side: "base", startLine: 7, endLine: 7 })).toBe("removed line 7");
	});
});
