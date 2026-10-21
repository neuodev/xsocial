import { describe, expect, it } from "vitest";

import { toCents } from "@/components/settings/budgets";

describe("toCents", () => {
	it.each([
		["2", 200],
		["2.5", 250],
		["1.99", 199],
		["50.00", 5000],
	])("reads $%s as %d cents", (typed, cents) => {
		expect(toCents(typed)).toBe(cents);
	});

	it.each([[""], ["-1"], ["abc"]])("reads %j as no amount", (typed) => {
		expect(toCents(typed)).toBeNull();
	});
});
