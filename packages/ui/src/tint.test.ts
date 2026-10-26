import { describe, expect, it } from "vitest";

import { tintOf } from "@/tint";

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
