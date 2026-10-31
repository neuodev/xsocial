import { describe, expect, it } from "vitest";

import { fromFiles, languageOf, sided, sidesOf, type Token } from "@/highlight";
import { hunksOf } from "@/unified";

const hunk = hunksOf(["@@ -1,3 +1,3 @@", " a", "-b", "+c", " d"].join("\n")).at(0);

// One plain token for `text`, as a side's tokens would hold it.
const plain = (text: string): Token[] => [{ text, light: null, dark: null }];

describe("languageOf", () => {
	it("knows a file's language by its extension", () => {
		expect(languageOf("api/src/lib.rs")).toBe("rust");
		expect(languageOf("web/page.tsx")).toBe("tsx");
		expect(languageOf("docs/pulls.md")).toBe("markdown");
		expect(languageOf("icons/busy.SVG")).toBe("html");
		expect(languageOf("Cargo.lock")).toBe(null);
		expect(languageOf(".gitignore")).toBe(null);
	});
});

describe("a hunk's sides", () => {
	it("reads each side as its own run of code", () => {
		if (hunk === undefined) throw new Error("a hunk");

		expect(sidesOf(hunk)).toEqual({ before: ["a", "b", "d"], after: ["a", "c", "d"] });
	});

	it("gives each line its tokens from its own side", () => {
		if (hunk === undefined) throw new Error("a hunk");
		const before = [plain("A"), plain("B"), plain("D")];
		const after = [plain("A'"), plain("C"), plain("D'")];

		const lines = sided(hunk, before, after).map((tokens) => tokens.at(0)?.text);

		expect(lines).toEqual(["A'", "B", "C", "D'"]);
	});
});

describe("colouring from the whole files", () => {
	// A hunk inside a doc comment, as GitHub cuts one: lines 21 and 22 after, 18 before.
	const comment = hunksOf(["@@ -18,1 +21,2 @@", "  *", "+ *   await d()"].join("\n"));

	it("gives each line its file's tokens by its number on its side", () => {
		const after = Array.from({ length: 30 }, (_, at) => plain(`after ${at + 1}`));

		const lines = fromFiles(comment, { before: null, after }).map((hunk) =>
			hunk.map((tokens) => tokens.at(0)?.text),
		);

		expect(lines).toEqual([["after 21", "after 22"]]);
	});

	it("takes a line out from before's file, and shows one no file holds plainly", () => {
		const removed = hunksOf(["@@ -7,1 +7,0 @@", "-gone"].join("\n"));
		const before = Array.from({ length: 10 }, (_, at) => plain(`before ${at + 1}`));

		expect(fromFiles(removed, { before, after: null }).at(0)?.at(0)?.at(0)?.text).toBe("before 7");
		expect(fromFiles(removed, { before: null, after: null }).at(0)?.at(0)?.at(0)?.text).toBe(
			"gone",
		);
	});
});
