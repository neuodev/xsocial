import type { Annotation, AnnotationReply } from "@/api";
import type { Row } from "@/components/pulls/rows";
import type { Commits } from "@/components/pulls/svg";

// A pull request's annotations among its rows (rows.ts), as GitHub and Zed set comments in a
// diff: each annotation's lines tinted while its thread is open, and its thread after its last
// line, in the file's card; one made at a commit its side has moved past since (a push) is
// outdated, its lines no longer the ones it was about: untinted, its thread at the file's end,
// as is one whose lines this patch doesn't show. The box annotating the lines selected comes
// after the last of them. A folded file, a picture or a file without a patch shows none of its
// own. Pure.
//
//   38   fn a() {
//   40 ▌   let x = 1;     ← tinted: lines 40–41, open
//   41 ▌   let x = 1;
//   ┌ (o) omar · lines 40–41 · Why twice? ┐   ← its thread
//   42   }
//   ┌ (j) jane · line 3 · Outdated ┐          ← at the file's end, its commit gone

// What is placed among the rows: the annotations, the commits the files were listed at (their
// sides' current commits, to tell an outdated one; null before they are known: none is), and the
// lines selected, by their file and the place of the last of them, if any are.
export type Placing = {
	annotations: readonly Annotation[];
	commits: Commits | null;
	draft: { path: string; to: number } | null;
};

// Whether two commits are one, however long either is written: "9f3c1d2" and its 40 digits are.
export function sameCommit(one: string, other: string): boolean {
	return one.startsWith(other) || other.startsWith(one);
}

// Whether `annotation` was made at a commit its side has moved past: never before the commits
// are known.
export function isOutdated(annotation: Annotation, commits: Commits | null): boolean {
	if (commits === null) return false;
	const current = annotation.side === "head" ? commits.head : commits.base;
	return !sameCommit(annotation.commit, current);
}

// The rows with the annotations placed among them: their lines tinted, their threads and the
// draft's box after the rows they follow, which hand their place as the card's last row on to
// the last of them.
export function placed(rows: readonly Row[], placing: Placing): Row[] {
	const after = new Map<number, Row[]>();
	const tinted = new Set<number>();
	const lines = linesByPath(rows);

	// Each annotation after its last line, its lines tinted while open; at its file's end when
	// outdated or not shown; nowhere for a file showing no lines.
	for (const annotation of placing.annotations) {
		const own = lines.get(annotation.path);
		if (own === undefined) continue;
		const outdated = isOutdated(annotation, placing.commits);
		const covered = outdated ? [] : coveredBy(annotation, own, rows);
		const last = covered.at(-1) ?? own.at(-1);
		if (last === undefined) continue;
		const row = rows.at(last);
		if (row === undefined || row.kind !== "line") continue;
		if (annotation.resolvedAt === null) tintBetween(covered, own, tinted);
		const thread: Row = {
			kind: "thread",
			key: `thread:${annotation.id}`,
			file: row.file,
			annotation,
			outdated,
			last: false,
		};
		after.set(last, [...(after.get(last) ?? []), thread]);
	}

	// The draft's box after the last line selected.
	const draft = placing.draft;
	if (draft !== null) {
		const at = (lines.get(draft.path) ?? []).find((index) => ordinalAt(rows, index) === draft.to);
		const row = at === undefined ? undefined : rows.at(at);
		if (at !== undefined && row?.kind === "line") {
			const box: Row = { kind: "draft", key: "draft", file: row.file, last: false };
			after.set(at, [...(after.get(at) ?? []), box]);
		}
	}

	return rows.flatMap((row, index) => laidWith(row, tinted.has(index), after.get(index) ?? []));
}

// A row as placed: tinted or not (the same row when unchanged, so it isn't drawn again), then
// the rows after it, the last of them closing the card in its place when it closed it.
function laidWith(row: Row, tint: boolean, following: Row[]): Row[] {
	if (row.kind !== "line") return [row];
	const closes = row.last && following.length > 0;
	const own = row.tint === tint && !closes ? row : { ...row, tint, last: row.last && !closes };
	if (following.length === 0) return [own];
	const lastOne = following.length - 1;
	return [own, ...following.map((next, at) => closing(next, closes && at === lastOne))];
}

// A thread's or the draft's row, closing the card or not.
function closing(row: Row, last: boolean): Row {
	if (row.kind === "thread" || row.kind === "draft") return { ...row, last };
	return row;
}

// Where each file's line rows are, by its path, in order.
function linesByPath(rows: readonly Row[]): Map<string, number[]> {
	const lines = new Map<string, number[]>();
	rows.forEach((row, index) => {
		if (row.kind !== "line") return;
		lines.set(row.file.path, [...(lines.get(row.file.path) ?? []), index]);
	});
	return lines;
}

// The line rows (of `own`, the file's) whose number on the annotation's side is among its lines:
// head 40–42 covers the lines numbered 40 to 42 after the change, not those taken out.
function coveredBy(annotation: Annotation, own: number[], rows: readonly Row[]): number[] {
	return own.filter((index) => {
		const row = rows.at(index);
		if (row === undefined || row.kind !== "line") return false;
		const number = annotation.side === "head" ? row.line.after : row.line.before;
		return number !== null && number >= annotation.startLine && number <= annotation.endLine;
	});
}

// Tints every line of the file from the first covered to the last, those between taken out or
// put in too, so the lines read as one block; nothing for none covered.
function tintBetween(covered: number[], own: number[], tinted: Set<number>) {
	const first = covered.at(0);
	const last = covered.at(-1);
	if (first === undefined || last === undefined) return;
	for (const index of own) {
		if (index >= first && index <= last) tinted.add(index);
	}
}

// The place among its file's lines of the line row at `index`; none for another row.
function ordinalAt(rows: readonly Row[], index: number): number | null {
	const row = rows.at(index);
	if (row === undefined || row.kind !== "line") return null;
	return row.ordinal;
}

// How many open threads each file has, by its path, for its header to say so, folded or not (a
// file viewed folds, its threads out of sight): resolved ones aren't counted.
//
//   a.ts open, a.ts open, a.ts resolved, b.ts open → a.ts 2, b.ts 1
export function openThreads(annotations: readonly Annotation[]): Map<string, number> {
	const counts = new Map<string, number>();
	for (const annotation of annotations) {
		if (annotation.resolvedBy !== null) continue;
		counts.set(annotation.path, (counts.get(annotation.path) ?? 0) + 1);
	}
	return counts;
}

// A change made to the annotations before the app answers, shown at once (page.tsx's
// `useOptimistic`): one made (with a stand-in id), its comment edited, resolved (`by` a member,
// at `at`) or opened again (`by` null), removed; a reply made, edited, removed.
export type Change =
	| { kind: "add"; annotation: Annotation }
	| { kind: "edit"; id: string; body: string | null }
	| { kind: "resolve"; id: string; by: string | null; at: number }
	| { kind: "remove"; id: string }
	| { kind: "reply"; reply: AnnotationReply }
	| { kind: "edit-reply"; id: string; body: string }
	| { kind: "remove-reply"; id: string };

// The annotations with `change` made.
//
//   [a1], add a2               → [a1, a2]
//   [a1 open], resolve a1 by o → [a1 resolved by o]
//   [a1 [p1]], remove-reply p1 → [a1 []]
export function changed(annotations: readonly Annotation[], change: Change): Annotation[] {
	if (change.kind === "add") return [...annotations, change.annotation];
	if (change.kind === "remove") return annotations.filter((one) => one.id !== change.id);
	return annotations.map((annotation) => changedOne(annotation, change));
}

// One annotation with `change` made, when it is about it or one of its replies; else itself.
function changedOne(annotation: Annotation, change: Change): Annotation {
	if (change.kind === "edit" && annotation.id === change.id) {
		return { ...annotation, body: change.body };
	}
	if (change.kind === "resolve" && annotation.id === change.id) {
		const at = change.by === null ? null : change.at;
		return { ...annotation, resolvedBy: change.by, resolvedAt: at };
	}
	if (change.kind === "reply" && annotation.id === change.reply.annotationId) {
		return { ...annotation, replies: [...annotation.replies, change.reply] };
	}
	if (change.kind === "edit-reply") {
		const replies = annotation.replies.map((reply) =>
			reply.id === change.id ? { ...reply, body: change.body } : reply,
		);
		return { ...annotation, replies };
	}
	if (change.kind === "remove-reply") {
		const replies = annotation.replies.filter((reply) => reply.id !== change.id);
		return { ...annotation, replies };
	}
	return annotation;
}
