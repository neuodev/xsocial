import { describe, expect, it } from "vitest";

import { share } from "@/components/runs/tiers";

describe("share", () => {
	it.each([
		[80, 200, 40],
		[12, 12, 100],
		[1, 3, 33],
	])("checked %d of %d is %d%%", (checked, planned, percent) => {
		expect(share(checked, planned)).toBe(percent);
	});

	it("has no share of a tier with no leads", () => {
		expect(share(0, 0)).toBeNull();
	});
});
