import { describe, expect, it } from "vitest";

import type { Pace } from "@/api";
import { paced } from "@/components/settings/pace";

// The base pace, before any limit.
const base: Pace = {
	pausedUntil: null,
	minGapMinutes: 10,
	maxGapMinutes: 20,
	mostADay: null,
	strikes: 0,
};

const when = () => "Sat 2:30 PM";

describe("the pace's line", () => {
	it("says nothing at the base pace, nor once only the ceiling is left", () => {
		expect(paced(base, when)).toBeNull();
		expect(paced({ ...base, mostADay: 16 }, when)).toBeNull();
	});

	it("says until when LinkedIn has the account paused, and the pace after", () => {
		const paused = {
			pausedUntil: 1,
			minGapMinutes: 20,
			maxGapMinutes: 40,
			mostADay: 16,
			strikes: 1,
		};

		expect(paced(paused, when)).toBe(
			"LinkedIn is limiting your account: nothing goes out until Sat 2:30 PM, and your queue moved to after it. Then 20 to 40 minutes apart, at most 16 a day. Xsocial eases back on its own as they go out.",
		);
	});

	it("says the gaps are still stretched once the pause is over", () => {
		const slower = { ...base, minGapMinutes: 18, maxGapMinutes: 36, mostADay: 17, strikes: 0 };

		expect(paced(slower, when)).toBe(
			"Paced slower since LinkedIn limited your account: 18 to 36 minutes apart, at most 17 a day. Xsocial eases back on its own as they go out.",
		);
	});
});
