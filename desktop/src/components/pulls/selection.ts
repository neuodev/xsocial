import type { PatchLine } from "@xsocial/ui";

import type { Side } from "@/api";

// Lines of a file selected to annotate (list.tsx), as Zed and GitHub select them: a press on a
// line's number selects it, a drag or a shift-press stretches the selection to another line of
// the same file. Lines are named by their place among the file's lines (`ordinal`, rows.ts), as a
// selection may cross hunks. Pure.

// The lines selected: the file's, from where the press began (`anchor`) to where it is now
// (`head`), either above the other; `dragging` while the press is held.
export type Selection = { path: string; anchor: number; head: number; dragging: boolean };

// The first and last places a selection covers, in order: anchor 7, head 3 → 3 to 7.
export function rangeOf(selection: Selection): { from: number; to: number } {
	return {
		from: Math.min(selection.anchor, selection.head),
		to: Math.max(selection.anchor, selection.head),
	};
}

// Whether the line at `ordinal` of the file at `path` is selected.
export function isSelected(selection: Selection | null, path: string, ordinal: number): boolean {
	if (selection === null || selection.path !== path) return false;
	const { from, to } = rangeOf(selection);
	return ordinal >= from && ordinal <= to;
}

// The selection after a press on the line at `ordinal` of the file at `path`: stretched from its
// anchor with shift held in the same file, else begun there; held until the press is let go.
//
//   none, press 5          → 5 to 5, dragging
//   3 to 3, shift-press 8  → 3 to 8, dragging
//   3 to 3 in a.ts, shift-press 8 in b.ts → 8 to 8 in b.ts
export function pressed({
	selection,
	path,
	ordinal,
	shift,
}: {
	selection: Selection | null;
	path: string;
	ordinal: number;
	shift: boolean;
}): Selection {
	if (shift && selection !== null && selection.path === path) {
		return { ...selection, head: ordinal, dragging: true };
	}
	return { path, anchor: ordinal, head: ordinal, dragging: true };
}

// The selection after the press, held, moves over the line at `ordinal` of the file at `path`:
// stretched to it in the same file; unchanged otherwise, or once let go.
export function dragged(selection: Selection | null, path: string, ordinal: number) {
	if (selection === null || !selection.dragging || selection.path !== path) return selection;
	if (selection.head === ordinal) return selection;
	return { ...selection, head: ordinal };
}

// Which lines an annotation of `lines` keeps: those after the change (`head`), numbered as the
// head reads, when any of them is there; else those taken out (`base`), numbered as the base
// reads. None for no lines.
//
//   kept 10, removed (11 before), added 11, added 12 → head 10 to 12
//   removed 4, removed 5                            → base 4 to 5
export function spanOf(
	lines: readonly PatchLine[],
): { side: Side; startLine: number; endLine: number } | null {
	const after = numbers(lines.map((line) => line.after));
	if (after.length > 0) return { side: "head", ...bounds(after) };
	const before = numbers(lines.map((line) => line.before));
	if (before.length > 0) return { side: "base", ...bounds(before) };
	return null;
}

// The numbers among `values`, without the gaps.
function numbers(values: (number | null)[]): number[] {
	return values.filter((value): value is number => value !== null);
}

// The lowest and highest of `values` (none empty): [12, 10, 11] → 10 to 12.
function bounds(values: number[]): { startLine: number; endLine: number } {
	return { startLine: Math.min(...values), endLine: Math.max(...values) };
}

// How lines are said in a thread: "line 7", "lines 40–42"; "removed" before for the base's.
//
//   head 40 to 42 → "lines 40–42"; base 7 to 7 → "removed line 7"
export function linesSaid({
	side,
	startLine,
	endLine,
}: {
	side: Side;
	startLine: number;
	endLine: number;
}): string {
	const removed = side === "base" ? "removed " : "";
	if (startLine === endLine) return `${removed}line ${startLine}`;
	return `${removed}lines ${startLine}–${endLine}`;
}
