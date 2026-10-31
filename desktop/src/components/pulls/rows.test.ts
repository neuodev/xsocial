import { hunksOf } from "@xsocial/ui";
import { describe, expect, it } from "vitest";

import type { ChangedFile } from "@/api";
import type { Laid } from "@/components/pulls/order";
import {
	estimateOf,
	indexOf,
	openAtFirst,
	pinnedOf,
	type Reading,
	rowsOf,
} from "@/components/pulls/rows";

function file(path: string, patch: string | null): ChangedFile {
	return { path, status: "modified", additions: 2, deletions: 1, patch, previous: null };
}

const sql = file("b.sql", ["@@ -1,2 +1,2 @@", " a", "-b", "+c", "@@ -9 +9 @@", " d"].join("\n"));
const image = file("logo.png", null);

const laid: Laid = {
	sections: [
		{
			key: "l1",
			title: "Schema",
			description: "SQL.",
			files: [
				{ file: sql, why: "Adds it." },
				{ file: image, why: "Draws it." },
			],
		},
	],
	tests: [file("a.test.ts", "@@ -1 +1 @@\n+x")],
};

// Every file open, its patch read as GitHub's, none a picture.
const open: Reading = {
	isOpen: () => true,
	hunksOf: (shown) => hunksOf(shown.patch ?? ""),
	renderedOf: () => null,
};

// The rows as short names: a heading by its title, a header by its path, a line by its text and
// edges, a note, the tests' heading.
function named(rows: ReturnType<typeof rowsOf>): string[] {
	return rows.map((row) => {
		if (row.kind === "heading") return `# ${row.title}`;
		if (row.kind === "tests") return `# Tests (${row.count})`;
		if (row.kind === "file") return row.file.path;
		if (row.kind === "note") return "(no patch)";
		if (row.kind === "picture") return "(picture)";
		if (row.kind === "thread") return `(thread ${row.annotation.id})`;
		if (row.kind === "draft") return "(draft)";
		const edges = [row.first ? "first" : "", row.gap ? "gap" : "", row.last ? "last" : ""];
		return `  ${row.line.text} ${edges.filter(Boolean).join(" ")}`.trimEnd();
	});
}

describe("rowsOf", () => {
	it("lays each open file's lines under its header, hunks parted, the tests folded", () => {
		expect(named(rowsOf(laid, false, open))).toEqual([
			"# Schema",
			"b.sql",
			"  a first",
			"  b",
			"  c",
			"  d gap last",
			"logo.png",
			"(no patch)",
			"# Tests (1)",
		]);
	});

	it("shows a folded file's header alone, and the tests while they are open", () => {
		const folded: Reading = { ...open, isOpen: (shown) => shown.path !== "b.sql" };

		expect(named(rowsOf(laid, true, folded))).toEqual([
			"# Schema",
			"b.sql",
			"logo.png",
			"(no patch)",
			"# Tests (1)",
			"a.test.ts",
			"  x first last",
		]);
	});

	it("draws a picture shown as one in place of its lines, and its lines once raw", () => {
		const svg = file("a.svg", "@@ -0,0 +1 @@\n+<svg/>");
		const drawn: Laid = {
			sections: [{ key: "l1", title: "UI", description: null, files: [{ file: svg, why: null }] }],
			tests: [],
		};
		const rendered: Reading = { ...open, renderedOf: () => true };
		const raw: Reading = { ...open, renderedOf: () => false };

		expect(named(rowsOf(drawn, false, rendered))).toEqual(["# UI", "a.svg", "(picture)"]);
		expect(named(rowsOf(drawn, false, raw))).toEqual(["# UI", "a.svg", "  <svg/> first last"]);
	});
});

describe("indexOf", () => {
	it("finds a file's header, and none for a folded test", () => {
		expect(indexOf(rowsOf(laid, false, open), "logo.png")).toBe(6);
		expect(indexOf(rowsOf(laid, false, open), "a.test.ts")).toBe(null);
	});
});

describe("pinnedOf", () => {
	it("pins the file whose lines are at the top, and none over a heading or a header", () => {
		const rows = rowsOf(laid, false, open);

		expect(pinnedOf(rows.at(3))?.path).toBe("b.sql");
		expect(pinnedOf(rows.at(7))?.path).toBe("logo.png");
		expect(pinnedOf(rows.at(1))).toBe(null);
		expect(pinnedOf(rows.at(0))).toBe(null);
		const picture = { kind: "picture" as const, key: "a.svg#picture", file: sql, last: true };
		expect(pinnedOf(picture)?.path).toBe("b.sql");
	});
});

describe("openAtFirst", () => {
	it("opens a small change or a picture, folds a viewed file, a test, or a large patch", () => {
		const big = { ...sql, additions: 380, deletions: 30 };
		const shown = { file: sql, viewed: false, test: false, rendered: false };

		expect(openAtFirst(shown)).toBe(true);
		expect(openAtFirst({ ...shown, viewed: true })).toBe(false);
		expect(openAtFirst({ ...shown, test: true })).toBe(false);
		expect(openAtFirst({ ...shown, file: big })).toBe(false);
		expect(openAtFirst({ ...shown, file: big, rendered: true })).toBe(true);
		expect(openAtFirst({ ...shown, viewed: true, rendered: true })).toBe(false);
	});
});

describe("estimateOf", () => {
	it("knows a line's and a picture's heights exactly, and guesses the rest", () => {
		const rows = rowsOf(laid, false, open);
		const [heading, header, line] = rows;
		if (heading === undefined || header === undefined || line === undefined) {
			throw new Error("rows");
		}
		const heights = { line: 20, picture: 278 };

		expect(estimateOf(line, heights)).toBe(20);
		expect(estimateOf({ kind: "picture", key: "p", file: sql, last: true }, heights)).toBe(278);
		expect(estimateOf(header, heights)).toBe(96);
		expect(estimateOf(heading, heights)).toBe(48);
	});
});
