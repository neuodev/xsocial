import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { TINT_HEXES, tintColorOf, tintOf } from "@/tint";

describe("tintOf", () => {
	it("picks by the characters and their places", () => {
		expect(tintOf("ab")).toBe("bg-avatar-6");
		expect(tintOf("")).toBe("bg-avatar-1");
	});

	it("gives the same person the same colour, and others others", () => {
		const jane = "0192f3a1-jane";
		expect(tintOf(jane)).toBe(tintOf(jane));
		const keys = ["u1", "u2", "u3", "u4", "u5", "u6", "u7", "u8"];
		expect(new Set(keys.map(tintOf)).size).toBeGreaterThan(1);
	});
});

describe("tintColorOf", () => {
	it("gives the avatar's colour as #rrggbb, the one form Tiptap's carets take", () => {
		expect(tintColorOf("ab")).toBe("#3b8fd6");
		expect(tintColorOf("")).toBe("#5e6ad2");
		expect(tintColorOf("0192f3a1-jane")).toMatch(/^#[0-9a-f]{6}$/);
	});

	it("matches styles.css's avatar colours, one for one", () => {
		const css = readFileSync(path.join(import.meta.dirname, "styles.css"), "utf8");
		const declared = [...css.matchAll(/--color-avatar-(\d): (#[0-9a-f]{6});/g)].map((match) =>
			match.at(2),
		);
		expect(declared).toEqual([...TINT_HEXES]);
	});
});
