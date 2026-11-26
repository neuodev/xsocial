import { describe, expect, it } from "vitest";

import type { EngagementDay } from "@/api";
import { sumDayCounts } from "@/components/analytics/analytics";
import { rate } from "@/components/analytics/section";

/** Makes the engagement of the day `date`, every count 0 but those given. */
function makeEngagementDay(date: string, counts: Partial<EngagementDay>): EngagementDay {
	return {
		date,
		collected: 0,
		proposed: 0,
		commented: 0,
		engaged: 0,
		scheduled: 0,
		skipped: 0,
		toReview: 0,
		writing: 0,
		failed: 0,
		...counts,
	};
}

describe("rate", () => {
	it("gives a part's share of the whole as a whole percent", () => {
		expect(rate(3, 10)).toBe("30%");
		expect(rate(1, 3)).toBe("33%");
		expect(rate(0, 10)).toBe("0%");
	});

	it("has none without a whole", () => {
		expect(rate(0, 0)).toBeNull();
	});
});

describe("sumDayCounts", () => {
	it("adds every count of the days up", () => {
		const engagementDays = [
			makeEngagementDay("2026-10-11", { collected: 2, proposed: 2, commented: 1, skipped: 1 }),
			makeEngagementDay("2026-10-12", { collected: 3, proposed: 2, toReview: 2 }),
		];

		expect(sumDayCounts(engagementDays)).toEqual({
			collected: 5,
			proposed: 4,
			commented: 1,
			engaged: 0,
			scheduled: 0,
			skipped: 1,
			toReview: 2,
			writing: 0,
			failed: 0,
		});
	});

	it("is all zeros for no days", () => {
		expect(sumDayCounts([]).collected).toBe(0);
	});
});
