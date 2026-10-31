import { describe, expect, it } from "vitest";

import { isCleared, isEcho } from "@/editor/field";

describe("isEcho", () => {
	it("knows the field's own edit coming back, even a keystroke late", () => {
		expect(isEcho(["Pay", "Payr"], "Payr")).toBe(true);
		expect(isEcho(["Pay", "Payr"], "Pay")).toBe(true);
	});

	it("knows a blank text coming back as none", () => {
		expect(isEcho(["  "], "")).toBe(true);
	});

	it("takes another member's edit for theirs", () => {
		expect(isEcho(["Payroll"], "Fast Payroll")).toBe(false);
		expect(isEcho([], "Payroll")).toBe(false);
		expect(isEcho(["Payroll"], "")).toBe(false);
	});
});

describe("isCleared", () => {
	it("knows a text sent, emptied by its screen while typed in", () => {
		expect(isCleared(["Fixed", "Fixed."], "")).toBe(true);
	});

	it("leaves the field's own emptying, and any other text, to typing", () => {
		expect(isCleared(["Fixed", ""], "")).toBe(false);
		expect(isCleared(["Fixed"], "Fix")).toBe(false);
	});
});
