import { describe, expect, it } from "vitest";

import { hunksOf } from "@/unified";

describe("hunksOf", () => {
	it("numbers each line on the sides it is on", () => {
		const patch = [
			"@@ -10,3 +10,4 @@ fn main() {",
			" let a = 1;",
			"-let b = 2;",
			"+let b = 3;",
			"+let c = 4;",
			" let d = 5;",
		].join("\n");

		const [hunk] = hunksOf(patch);

		expect(hunk?.header).toBe("@@ -10,3 +10,4 @@ fn main() {");
		expect(hunk?.lines).toEqual([
			{ kind: "same", text: "let a = 1;", before: 10, after: 10, change: null },
			{ kind: "removed", text: "let b = 2;", before: 11, after: null, change: "modified" },
			{ kind: "added", text: "let b = 3;", before: null, after: 11, change: "modified" },
			{ kind: "added", text: "let c = 4;", before: null, after: 12, change: "modified" },
			{ kind: "same", text: "let d = 5;", before: 12, after: 13, change: null },
		]);
	});

	it("starts each hunk at its header's lines", () => {
		const patch = ["@@ -1 +1 @@", "-a", "+b", "@@ -40,2 +40,2 @@", " c"].join("\n");

		const hunks = hunksOf(patch);

		expect(hunks).toHaveLength(2);
		expect(hunks.at(1)?.lines).toEqual([
			{ kind: "same", text: "c", before: 40, after: 40, change: null },
		]);
	});

	it("marks each run of changed lines by what it did, as Zed's gutter does", () => {
		const patch = ["@@ -1,4 +1,4 @@", " a", "+b", " c", "-d", " e", "-f", "+g"].join("\n");

		const changes = hunksOf(patch)
			.at(0)
			?.lines.map((line) => line.change);

		expect(changes).toEqual([null, "added", null, "removed", null, "modified", "modified"]);
	});

	it("reads a new file from line 1, and leaves notes out", () => {
		const patch = [
			"@@ -0,0 +1,2 @@",
			"+CREATE TABLE diffs (",
			"+);",
			"\\ No newline at end of file",
			"",
		].join("\n");

		const lines = hunksOf(patch).at(0)?.lines;

		expect(lines?.map((line) => line.after)).toEqual([1, 2]);
		expect(lines?.every((line) => line.kind === "added")).toBe(true);
	});

	it("keeps a line's own spaces, an empty line of code included", () => {
		const lines = hunksOf(["@@ -1,2 +1,2 @@", "     indented", " "].join("\n")).at(0)?.lines;

		expect(lines?.map((line) => line.text)).toEqual(["    indented", ""]);
	});

	it("has no hunks for no patch text", () => {
		expect(hunksOf("")).toEqual([]);
	});
});
