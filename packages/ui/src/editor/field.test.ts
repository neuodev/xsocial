import { describe, expect, it } from "vitest";

import { isEcho } from "@/editor/field";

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
