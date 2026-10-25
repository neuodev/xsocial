import { describe, expect, it } from "vitest";

import { bestTimeOf, groupName, percent, spanOf } from "@/components/content/insights/labels";

describe("spanOf", () => {
	it("reads the days up to now", () => {
		expect(spanOf(30, 1_792_886_400_000)).toEqual({
			after: 1_790_294_400_000,
			before: 1_792_886_400_000,
		});
	});
});

describe("percent", () => {
	it("writes a rate to a tenth of a percent", () => {
		expect(percent(0.0413)).toBe("4.1%");
		expect(percent(0.05)).toBe("5.0%");
		expect(percent(0)).toBe("0.0%");
	});
});

describe("bestTimeOf", () => {
	it("says a best time, or how far a channel is from one", () => {
		const said = bestTimeOf({
			channel: "linkedin-j",
			counted: 12,
			best: { weekday: "tuesday", hour: 9, rate: 0.041, posts: 3 },
		});
		expect(said.startsWith("Tuesdays, ")).toBe(true);
		expect(said.endsWith(" · 4.1% over 3 posts")).toBe(true);
		expect(bestTimeOf({ channel: "linkedin-j", counted: 4, best: null })).toBe(
			"Not enough yet: 4 of 10 posts a week old",
		);
		expect(bestTimeOf({ channel: "linkedin-j", counted: 12, best: null })).toBe(
			"Not enough yet: no time with 3 posts",
		);
	});
});

describe("groupName", () => {
	it("names a group, a tag by its own name", () => {
		expect(groupName("formats", "document")).toBe("Documents");
		expect(groupName("sources", "ref")).toBe("From a ref");
		expect(groupName("tags", "Hiring")).toBe("Hiring");
	});
});
