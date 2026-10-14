import { describe, expect, it } from "vitest";

import { ago } from "@/time";

const MINUTE = 60 * 1000;

describe("ago", () => {
	const now = Date.UTC(2026, 9, 10, 12);

	it.each([
		[0, "now"],
		[30 * 1000, "now"],
		[5 * MINUTE, "5 min. ago"],
		[3 * 60 * MINUTE, "3 hr. ago"],
		[24 * 60 * MINUTE, "yesterday"],
		[4 * 24 * 60 * MINUTE, "4 days ago"],
	])("reads %i ms ago as %s", (elapsed, expected) => {
		expect(ago(now - elapsed, now)).toBe(expected);
	});

	it("reads a time in the future as now", () => {
		expect(ago(now + MINUTE, now)).toBe("now");
	});
});
