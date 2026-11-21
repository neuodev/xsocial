import type { ToReview } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { moved } from "@/panel/views/review/moves";

// 12 waiting (3 high, 5 medium, 4 low), 1 snoozed, 4 archived.
const COUNTS: ToReview = {
	total: 12,
	byImportance: { high: 3, medium: 5, low: 4 },
	snoozed: 1,
	archived: 4,
};

describe("moved", () => {
	it("takes a settled activity out of its level", () => {
		const after = moved(COUNTS, { importance: "high", from: null, to: "gone" });

		expect(after).toEqual({ ...COUNTS, total: 11, byImportance: { high: 2, medium: 5, low: 4 } });
	});

	it("moves a snoozed activity onto its shelf, and a woken one back", () => {
		const snoozed = moved(COUNTS, { importance: "low", from: null, to: "snoozed" });
		const woken = moved(COUNTS, { importance: "low", from: "snoozed", to: null });

		expect(snoozed).toEqual({
			...COUNTS,
			total: 11,
			byImportance: { high: 3, medium: 5, low: 3 },
			snoozed: 2,
		});
		expect(woken).toEqual({
			...COUNTS,
			total: 13,
			byImportance: { high: 3, medium: 5, low: 5 },
			snoozed: 0,
		});
	});

	it("counts an unranked activity with medium", () => {
		const after = moved(COUNTS, { importance: null, from: null, to: "archived" });

		expect(after.byImportance.medium).toBe(4);
		expect(after.archived).toBe(5);
	});

	it("deletes an archived activity off its shelf alone", () => {
		const after = moved(COUNTS, { importance: "high", from: "archived", to: "gone" });

		expect(after).toEqual({ ...COUNTS, archived: 3 });
	});

	it("never counts below none", () => {
		const none: ToReview = {
			total: 0,
			byImportance: { high: 0, medium: 0, low: 0 },
			snoozed: 0,
			archived: 0,
		};

		expect(moved(none, { importance: "high", from: null, to: "gone" })).toEqual(none);
	});
});
