import { hunksOf } from "@xsocial/ui";
import { describe, expect, it } from "vitest";

import type { Annotation, ChangedFile } from "@/api";
import type { Laid } from "@/components/pulls/order";
import { type Row, rowsOf } from "@/components/pulls/rows";
import { changed, isOutdated, openThreads, placed, sameCommit } from "@/components/pulls/threads";

// b.sql: kept 1 (a), removed 2 (b), added 2 (c), kept 3 (d).
const sql: ChangedFile = {
	path: "b.sql",
	status: "modified",
	additions: 1,
	deletions: 1,
	patch: ["@@ -1,3 +1,3 @@", " a", "-b", "+c", " d"].join("\n"),
	previous: null,
};
const laid: Laid = {
	sections: [{ key: "l1", title: "Schema", description: null, files: [{ file: sql, why: null }] }],
	tests: [],
};
const rows = rowsOf(laid, false, {
	isOpen: () => true,
	hunksOf: (file) => hunksOf(file.patch ?? ""),
	renderedOf: () => null,
});
const commits = { repositoryId: "r1", head: "9f3c1d2aaaa", base: "1d5fe91bbbb" };

function annotation(id: string, change: Partial<Annotation>): Annotation {
	return {
		id,
		repositoryId: "r1",
		number: 118,
		path: "b.sql",
		side: "head",
		startLine: 2,
		endLine: 3,
		commit: "9f3c1d2",
		body: null,
		createdBy: "omar",
		createdAt: 1,
		updatedAt: 1,
		resolvedBy: null,
		resolvedAt: null,
		replies: [],
		...change,
	};
}

// Each row as a line: a line's text with its tint ("▌") and whether it closes the card.
function named(placedRows: Row[]): string[] {
	return placedRows.map((row) => {
		if (row.kind === "line")
			return `${row.tint ? "▌" : " "}${row.line.text}${row.last ? " last" : ""}`;
		if (row.kind === "thread")
			return `(${row.annotation.id}${row.outdated ? " outdated" : ""}${row.last ? " last" : ""})`;
		if (row.kind === "draft") return `(draft${row.last ? " last" : ""})`;
		return row.kind;
	});
}

describe("placed", () => {
	it("tints an open annotation's lines and sets its thread after the last", () => {
		const shown = placed(rows, { annotations: [annotation("a1", {})], commits, draft: null });

		expect(named(shown)).toEqual(["heading", "file", " a", " b", "▌c", "▌d", "(a1 last)"]);
	});

	it("keeps lines taken out between those of the head tinted, as one block", () => {
		const across = annotation("a1", { startLine: 1, endLine: 2 });
		const shown = placed(rows, { annotations: [across], commits, draft: null });

		expect(named(shown)).toEqual(["heading", "file", "▌a", "▌b", "▌c", "(a1)", " d last"]);
	});

	it("tints none of a resolved one, and sets an outdated one at the file's end", () => {
		const resolved = annotation("a1", {
			side: "base",
			startLine: 2,
			endLine: 2,
			commit: "1d5fe91",
			resolvedAt: 5,
		});
		const outdated = annotation("a2", { commit: "0000000" });
		const shown = placed(rows, { annotations: [resolved, outdated], commits, draft: null });

		expect(named(shown)).toEqual([
			"heading",
			"file",
			" a",
			" b",
			"(a1)",
			" c",
			" d",
			"(a2 outdated last)",
		]);
	});

	it("sets the draft's box after the last line selected", () => {
		const shown = placed(rows, { annotations: [], commits, draft: { path: "b.sql", to: 1 } });

		expect(named(shown)).toEqual(["heading", "file", " a", " b", "(draft)", " c", " d last"]);
	});

	it("keeps a row unchanged when nothing is placed by it", () => {
		const shown = placed(rows, { annotations: [], commits: null, draft: null });

		expect(shown.at(2)).toBe(rows.at(2));
	});
});

describe("openThreads", () => {
	it("counts each file's open threads, not its resolved ones", () => {
		const counts = openThreads([
			annotation("a1", {}),
			annotation("a2", {}),
			annotation("a3", { resolvedBy: "jane", resolvedAt: 5 }),
			annotation("a4", { path: "c.ts" }),
		]);

		expect([...counts]).toEqual([
			["b.sql", 2],
			["c.ts", 1],
		]);
	});
});

describe("outdated", () => {
	it("reads one commit however long it is written", () => {
		expect(sameCommit("9f3c1d2", "9f3c1d2aaaa")).toBe(true);
		expect(sameCommit("9f3c1d2", "1d5fe91")).toBe(false);
		expect(isOutdated(annotation("a1", { side: "base", commit: "1d5fe91" }), commits)).toBe(false);
		expect(isOutdated(annotation("a1", { commit: "1d5fe91" }), commits)).toBe(true);
		expect(isOutdated(annotation("a1", { commit: "1d5fe91" }), null)).toBe(false);
	});
});

describe("changed", () => {
	const reply = {
		id: "p1",
		annotationId: "a1",
		body: "Why?",
		createdBy: "jane",
		createdAt: 2,
		updatedAt: 2,
	};

	it("makes each change at once", () => {
		const one = [annotation("a1", {})];

		expect(changed(one, { kind: "add", annotation: annotation("a2", {}) })).toHaveLength(2);
		expect(changed(one, { kind: "remove", id: "a1" })).toEqual([]);
		expect(changed(one, { kind: "edit", id: "a1", body: "Why?" }).at(0)?.body).toBe("Why?");
		const resolved = changed(one, { kind: "resolve", id: "a1", by: "jane", at: 9 }).at(0);
		expect([resolved?.resolvedBy, resolved?.resolvedAt]).toEqual(["jane", 9]);
		const opened = changed([resolved ?? one[0]], { kind: "resolve", id: "a1", by: null, at: 10 });
		expect(opened.at(0)?.resolvedAt).toBeNull();
	});

	it("adds, edits and removes a reply in its thread", () => {
		const replied = changed([annotation("a1", {})], { kind: "reply", reply });
		expect(replied.at(0)?.replies).toEqual([reply]);

		const edited = changed(replied, { kind: "edit-reply", id: "p1", body: "How?" });
		expect(edited.at(0)?.replies.at(0)?.body).toBe("How?");
		expect(changed(edited, { kind: "remove-reply", id: "p1" }).at(0)?.replies).toEqual([]);
	});
});
