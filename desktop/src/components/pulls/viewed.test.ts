import { describe, expect, it } from "vitest";

import { boxOf, marked, pressOf } from "@/components/pulls/viewed";

describe("marked", () => {
	it("adds the files newly viewed after the rest, and drops the unmarked", () => {
		expect(marked(["a"], { paths: ["b", "a"], viewed: true })).toEqual(["a", "b"]);
		expect(marked(["a", "b"], { paths: ["a"], viewed: false })).toEqual(["b"]);
	});
});

describe("a folder's box", () => {
	const viewed = new Set(["src/a.ts", "src/b.ts"]);

	it("ticks once every file under it is viewed, partly while some are", () => {
		expect(boxOf(["src/a.ts", "src/b.ts"], viewed)).toEqual({ checked: true, partly: false });
		expect(boxOf(["src/a.ts", "src/c.ts"], viewed)).toEqual({ checked: false, partly: true });
		expect(boxOf(["src/c.ts"], viewed)).toEqual({ checked: false, partly: false });
		expect(boxOf([], viewed)).toEqual({ checked: false, partly: false });
	});

	it("marks every file under it, unless all are viewed: then unmarks them", () => {
		expect(pressOf(["src/a.ts", "src/c.ts"], viewed)).toEqual({
			paths: ["src/a.ts", "src/c.ts"],
			viewed: true,
		});
		expect(pressOf(["src/a.ts", "src/b.ts"], viewed)).toEqual({
			paths: ["src/a.ts", "src/b.ts"],
			viewed: false,
		});
	});
});
