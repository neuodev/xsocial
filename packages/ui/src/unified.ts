// A file's patch as GitHub gives it (a unified diff's hunks, without the file's own header),
// read into its hunks and lines, each line with its number in the file before and after, for
// `Patch` (patch.tsx) to draw as GitHub does. Pure.
//
//   @@ -10,3 +10,4 @@ fn main() {     → a hunk, from line 10 before and 10 after
//    let a = 1;                        → same,    10 → 10
//   -let b = 2;                        → removed, 11 → none
//   +let b = 3;                        → added,   none → 11
//   +let c = 4;                        → added,   none → 12
//   \ No newline at end of file        → left out: it says nothing of the code

// What a line of a hunk is: kept as it was, taken out, or put in.
export type PatchLineKind = "same" | "removed" | "added";

// What a run of changed lines did, as Zed marks it in its gutter: only put lines in, only took
// them out, or both (a change of what was there).
export type PatchChange = "added" | "removed" | "modified";

// A line of a hunk: its text (without its sign), its number in the file before and after (none
// on the side it isn't on), and, for a changed line, what its run of changed lines did.
export type PatchLine = {
	kind: PatchLineKind;
	text: string;
	before: number | null;
	after: number | null;
	change: PatchChange | null;
};

// A hunk: its header as GitHub writes it ("@@ -10,3 +10,4 @@ fn main() {"), and its lines.
export type PatchHunk = { header: string; lines: PatchLine[] };

// Where a hunk starts, before and after, read from its header: "@@ -10,3 +10,4 @@" → 10, 10;
// "@@ -0,0 +1,2 @@" (a new file) → 0, 1. None for a line that isn't a hunk's header.
const HEADER = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/;

// The hunks of `patch`, each line numbered on its sides. Lines before the first header (none
// in GitHub's patches) are left out, as is "\ No newline at end of file".
//
// | patch line             | kind    | before → after |
// | ---------------------- | ------- | -------------- |
// | `@@ -10,3 +10,4 @@`    | header  | starts 10, 10  |
// | ` let a = 1;`          | same    | 10 → 10        |
// | `-let b = 2;`          | removed | 11 → none      |
// | `+let b = 3;`          | added   | none → 11      |
export function hunksOf(patch: string): PatchHunk[] {
	const hunks: PatchHunk[] = [];
	// The next line's numbers, before and after, as the hunk read so far leaves them.
	let before = 0;
	let after = 0;
	for (const text of patch.split("\n")) {
		const starts = startsOf(text);
		if (starts !== null) {
			before = starts.before;
			after = starts.after;
			hunks.push({ header: text, lines: [] });
			continue;
		}
		const hunk = hunks.at(-1);
		const line = lineOf(text, before, after);
		if (hunk === undefined || line === null) continue;
		hunk.lines.push(line);
		if (line.before !== null) before += 1;
		if (line.after !== null) after += 1;
	}
	return hunks.map((hunk) => ({ ...hunk, lines: marked(hunk.lines) }));
}

// Each changed line marked with what its run of changed lines (between two kept ones) did:
// added only, removed only, or both, modified.
//
//   " a", "-b", "+c", " d", "+e" → b, c modified; e added
function marked(lines: PatchLine[]): PatchLine[] {
	const runs: PatchLine[][] = [];
	for (const line of lines) {
		const run = runs.at(-1);
		const continues = run !== undefined && (run.at(0)?.kind === "same") === (line.kind === "same");
		if (continues) run.push(line);
		else runs.push([line]);
	}
	return runs.flatMap((run) => {
		const change = changeOf(run);
		return run.map((line) => ({ ...line, change: line.kind === "same" ? null : change }));
	});
}

// What a run of changed lines did: both added and removed is a modification.
function changeOf(run: PatchLine[]): PatchChange {
	const added = run.some((line) => line.kind === "added");
	const removed = run.some((line) => line.kind === "removed");
	if (added && removed) return "modified";
	if (added) return "added";
	return "removed";
}

// Where the hunk a header opens starts, before and after; none for a line that isn't one.
function startsOf(text: string): { before: number; after: number } | null {
	const header = HEADER.exec(text);
	const before = header?.at(1);
	const after = header?.at(2);
	if (before === undefined || after === undefined) return null;
	return { before: Number(before), after: Number(after) };
}

// A hunk's line by its sign, numbered `before` and `after` on the sides it is on; none for a
// note ("\ No newline at end of file") or the empty line a patch's last line break leaves.
function lineOf(text: string, before: number, after: number): PatchLine | null {
	const sign = text.at(0);
	const rest = text.slice(1);
	if (sign === "+") return { kind: "added", text: rest, before: null, after, change: null };
	if (sign === "-") return { kind: "removed", text: rest, before, after: null, change: null };
	if (sign === " ") return { kind: "same", text: rest, before, after, change: null };
	return null;
}
