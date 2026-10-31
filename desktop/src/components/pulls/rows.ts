import type { PatchHunk, PatchLine } from "@xsocial/ui";

import type { Annotation, ChangedFile } from "@/api";
import type { Laid } from "@/components/pulls/order";

// A pull request's page as the rows of its virtual list (list.tsx, @tanstack/react-virtual), a
// line of code each, as Zed's diff: each layer's heading; each file's header (with why it
// changed), then, while it is open, each of its patch's lines; then the tests' heading and,
// while open, the tests. Only the rows near the screen are mounted, however large the pull
// request, so it opens, scrolls and re-lays out (the agent's panel opening) at once, and the
// rows know their heights before they are drawn (a line of code's), so a fast scroll never shows
// a gap. Pure. The annotations' threads, and the box annotating lines selected, are placed among
// the lines after (threads.ts).

// A row: a layer's heading; a file's header (why it changed once ordered; a test's folded at
// first; `rendered` whether a picture shows as one, null for a file that can't), the card's last
// row when folded; one line of an open file's patch (`ordinal` its place among the file's lines,
// from 0; `gap` under a hairline when it opens a hunk after another; `first` under the header's
// edge; `last` closing the card; `tint` highlighted by an open annotation); an open picture drawn
// before and after (picture.tsx) in place of its lines, the card's last row unless threads follow
// it; the note of an open file GitHub gave no patch; an annotation's thread, after its last line
// (`lines` where it shows; `moved` onto them from an earlier commit's; `outdated` once its side
// moved past its commit and its lines were found nowhere); the box annotating the lines selected
// (or a picture), after them; or the tests' heading.
export type Row =
	| { kind: "heading"; key: string; title: string; count: number; description: string | null }
	| {
			kind: "file";
			key: string;
			file: ChangedFile;
			why: string | null;
			test: boolean;
			open: boolean;
			rendered: boolean | null;
	  }
	| {
			kind: "line";
			key: string;
			file: ChangedFile;
			hunk: number;
			at: number;
			line: PatchLine;
			ordinal: number;
			gap: boolean;
			first: boolean;
			last: boolean;
			tint: boolean;
	  }
	| { kind: "picture"; key: string; file: ChangedFile; last: boolean }
	| { kind: "note"; key: string; file: ChangedFile }
	| {
			kind: "thread";
			key: string;
			file: ChangedFile;
			annotation: Annotation;
			outdated: boolean;
			moved: boolean;
			lines: { startLine: number; endLine: number };
			last: boolean;
	  }
	| { kind: "draft"; key: string; file: ChangedFile; last: boolean }
	| { kind: "tests"; key: string; count: number };

// What laying the rows out asks: whether a file is open, its patch read into hunks, and whether
// it shows as a picture (null for one that can't: not an SVG).
export type Reading = {
	isOpen: (file: ChangedFile, test: boolean) => boolean;
	hunksOf: (file: ChangedFile) => PatchHunk[];
	renderedOf: (file: ChangedFile) => boolean | null;
};

// The rows of `laid`, the tests' files among them while `testsOpen`.
//
//   Schema [b.sql open, 2 lines], tests [a.test.ts], closed
//     → heading Schema, b.sql, line, line, tests (1)
export function rowsOf(laid: Laid, testsOpen: boolean, reading: Reading): Row[] {
	const layers = laid.sections.flatMap((section): Row[] => [
		{
			kind: "heading",
			key: `heading:${section.key}`,
			title: section.title,
			count: section.files.length,
			description: section.description,
		},
		...section.files.flatMap((shown) => fileRows(shown.file, shown.why, false, reading)),
	]);
	if (laid.tests.length === 0) return layers;
	const heading: Row = { kind: "tests", key: "tests", count: laid.tests.length };
	if (!testsOpen) return [...layers, heading];
	const tests = laid.tests.flatMap((file) => fileRows(file, null, true, reading));
	return [...layers, heading, ...tests];
}

// A file's rows: its header, then, while open, its picture while it shows as one, else its
// patch's lines, or its note when it has none.
function fileRows(file: ChangedFile, why: string | null, test: boolean, reading: Reading): Row[] {
	const open = reading.isOpen(file, test);
	const rendered = reading.renderedOf(file);
	const header: Row = { kind: "file", key: file.path, file, why, test, open, rendered };
	if (!open) return [header];
	if (rendered === true) {
		return [header, { kind: "picture", key: `${file.path}#picture`, file, last: true }];
	}
	if (file.patch === null) return [header, { kind: "note", key: `${file.path}#note`, file }];
	const hunks = reading.hunksOf(file);
	const count = hunks.reduce((sum, hunk) => sum + hunk.lines.length, 0);
	let seen = 0;
	const lines = hunks.flatMap((hunk, at) =>
		hunk.lines.map((line, index): Row => {
			seen += 1;
			return {
				kind: "line",
				key: `${file.path}#${at}:${index}`,
				file,
				hunk: at,
				at: index,
				line,
				ordinal: seen - 1,
				gap: at > 0 && index === 0,
				first: seen === 1,
				last: seen === count,
				tint: false,
			};
		}),
	);
	return [header, ...lines];
}

// Where the header of the file at `path` is among `rows`, for the tree to scroll to it; none
// for one not shown (a test while the tests are folded).
export function indexOf(rows: Row[], path: string): number | null {
	const index = rows.findIndex((row) => row.kind === "file" && row.file.path === path);
	if (index < 0) return null;
	return index;
}

// The most lines a file's patch shows unfolded at first: a larger one (a lockfile, a generated
// schema) starts folded, as GitHub's "Load diff"; a press opens it.
const MAX_OPEN_LINES = 400;

// Whether a file opens unfolded before any press: not once viewed, nor a test, nor a patch too
// large to read through at once; a picture shown as one (`rendered`) whatever its patch's size,
// as it is drawn the same height however long its text.
//
//   viewed → folded; a test → folded; +380 −30 (410 lines) → folded; +12 −3 → open;
//   an SVG of +900 −0 shown as a picture → open
export function openAtFirst({
	file,
	viewed,
	test,
	rendered,
}: {
	file: ChangedFile;
	viewed: boolean;
	test: boolean;
	rendered: boolean;
}): boolean {
	if (viewed || test) return false;
	if (rendered) return true;
	return file.additions + file.deletions <= MAX_OPEN_LINES;
}

// A row's height before it is drawn, in pixels: a line of code exactly `line` (the code's line
// height; a long line wrapping is measured once drawn); a picture exactly `picture` (its fixed
// height, picture.tsx); a heading 48; a file's header with its why and the gap above it 96; a
// note 36; a thread about 120 and the box annotating lines 160 (each measured once drawn).
//
//   a line at 12px code → 20; a picture → 278; a header → 96
export function estimateOf(row: Row, { line, picture }: { line: number; picture: number }): number {
	if (row.kind === "line") return line;
	if (row.kind === "picture") return picture;
	if (row.kind === "file") return 96;
	if (row.kind === "note") return 36;
	if (row.kind === "thread") return 120;
	if (row.kind === "draft") return 160;
	return 48;
}

// The file whose code is at the top of the screen, given the first row showing there: its
// header pinned over its lines, its picture or its threads (list.tsx), as Zed keeps it; none
// when a heading or a header is at the top itself.
export function pinnedOf(row: Row | undefined): ChangedFile | null {
	if (row === undefined) return null;
	if (row.kind === "heading" || row.kind === "file" || row.kind === "tests") return null;
	return row.file;
}
