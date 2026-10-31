import { useLatest } from "@xsocial/ui";
import { useEffect, useState } from "react";

import type { Annotation, ChangedFile } from "@/api";
import { fetchFile } from "@/components/pulls/contents";
import { type Commits, whereOn } from "@/components/pulls/svg";
import { isOutdated } from "@/components/pulls/threads";

// Where an outdated annotation's lines are now (threads.ts places it there): one made at a commit
// its side has moved past (a push) was about lines that may have moved, so its lines' text, read
// at its own commit, is looked for in the file at the commit shown, as GitHub keeps a comment on
// its line across pushes when the line itself didn't change. Found, it sits on those lines; else it
// stays outdated, at its file's end. Each file at a commit is fetched once (contents.ts).
//
//   made at 9f3c1d2 on lines 40–41 ("let a = 1;", "let b = 2;"); at cc0c747 three lines were put
//   above them → now lines 43–44

// Lines on a side, from the first to the last, both counted.
export type Lines = { startLine: number; endLine: number };

// Where lines `lines` of the text `before` are in the text `after`: the place their text reads the
// same, line for line (spaces at a line's end aside), nearest where they were (the earlier of two
// as near); none when they read nowhere so, or are only blank (any blank lines would match).
//
// | before                 | lines | after                          | now    |
// | ---------------------- | ----- | ------------------------------ | ------ |
// | a, b, c                | 2–3   | x, y, a, b, c                  | 4–5    |
// | a, b, c                | 2–2   | a, z, b, w, w, b (two "b"s)    | 3–3 (nearest) |
// | a, b, c                | 2–3   | a, B, c                        | none   |
// | a, "", c               | 2–2   | anything                       | none (blank) |
export function relocated(before: string, after: string, lines: Lines): Lines | null {
	const wanted = linesOf(before).slice(lines.startLine - 1, lines.endLine);
	if (wanted.length === 0 || wanted.every((line) => line === "")) return null;
	const there = linesOf(after);
	let best: number | null = null;
	for (let at = 0; at + wanted.length <= there.length; at += 1) {
		if (!readsAt(there, at, wanted)) continue;
		if (
			best === null ||
			Math.abs(at - (lines.startLine - 1)) < Math.abs(best - (lines.startLine - 1))
		) {
			best = at;
		}
	}
	if (best === null) return null;
	return { startLine: best + 1, endLine: best + wanted.length };
}

// A text's lines, each without the spaces at its end: "a \nb" → ["a", "b"].
function linesOf(text: string): string[] {
	return text.split("\n").map((line) => line.trimEnd());
}

// Whether `there` reads `wanted` from line `at` on.
function readsAt(there: readonly string[], at: number, wanted: readonly string[]): boolean {
	return wanted.every((line, offset) => there.at(at + offset) === line);
}

// Where each outdated annotation of `annotations` is now, by its id, in the files `files` (by
// path) at `commits`: worked out once its file is fetched at both commits, so it comes after the
// first draw; none for one whose lines read nowhere now, or whose file couldn't be read.
export function useAnchors({
	annotations,
	files,
	commits,
}: {
	annotations: readonly Annotation[];
	files: ReadonlyMap<string, ChangedFile>;
	commits: Commits | null;
}): ReadonlyMap<string, Lines> {
	const [found, setFound] = useState<{ key: string; anchors: ReadonlyMap<string, Lines> } | null>(
		null,
	);
	const moved = commits === null ? [] : annotations.filter((one) => isOutdated(one, commits));
	// What is worked out, as a key: the commits shown, and each outdated one's id and lines; the
	// work read again only when it changes, `moved` and `commits` read as they are then.
	const key = keyOf(moved, commits);
	const latest = useLatest({ moved, commits });

	useEffect(() => {
		const asked = latest.current;
		if (asked.commits === null || asked.moved.length === 0) return;
		let current = true;
		void anchorsOf(asked.moved, files, asked.commits).then((anchors) => {
			if (current) setFound({ key, anchors });
		});
		return () => {
			current = false;
		};
	}, [key, files, latest]);

	if (found === null || found.key !== key) return NONE;
	return found.anchors;
}

// No anchors: one map, so the rows aren't placed again each render.
const NONE: ReadonlyMap<string, Lines> = new Map();

// The key of what anchoring `moved` at `commits` works out: "cc0c747 1d5fe91\na1 40 41\n…".
function keyOf(moved: readonly Annotation[], commits: Commits | null): string {
	if (commits === null) return "";
	const each = moved.map((one) => `${one.id} ${one.startLine} ${one.endLine}`);
	return [`${commits.head} ${commits.base}`, ...each].join("\n");
}

// Each of `moved`'s lines now, by its id, those found.
async function anchorsOf(
	moved: readonly Annotation[],
	files: ReadonlyMap<string, ChangedFile>,
	commits: Commits,
): Promise<Map<string, Lines>> {
	const anchors = new Map<string, Lines>();
	await Promise.all(
		moved.map(async (annotation) => {
			const file = files.get(annotation.path);
			if (file === undefined) return;
			const now = await anchorOf(annotation, file, commits);
			if (now !== null) anchors.set(annotation.id, now);
		}),
	);
	return anchors;
}

// One annotation's lines now: its file read on its side at its own commit and at the one shown;
// none where either can't be read, or the file isn't on that side.
async function anchorOf(
	annotation: Annotation,
	file: ChangedFile,
	commits: Commits,
): Promise<Lines | null> {
	const own = { ...commits, head: annotation.commit, base: annotation.commit };
	const then = whereOn(file, annotation.side, own);
	const shown = whereOn(file, annotation.side, commits);
	if (then === null || shown === null) return null;
	const [before, after] = await Promise.all([fetchFile(then), fetchFile(shown)]);
	if (before.state === "failed" || after.state === "failed") return null;
	if (before.text === null || after.text === null) return null;
	return relocated(before.text, after.text, annotation);
}
