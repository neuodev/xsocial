import { describe, expect, it } from "vitest";

import { languageOf, sided, sidesOf, type Token } from "@/highlight";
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
