import { describe, expect, it } from "vitest";

import { armsOf, calendarDays, weightHelp } from "@/components/profile/activity";
import { activitiesText } from "@/components/profile/sentences";

describe("calendarDays", () => {
	it("counts a day's activities of either kind together", () => {
		expect(calendarDays([{ date: "2026-10-12", posts: 1, comments: 2 }])).toEqual([
			{ date: "2026-10-12", count: 3 },
		]);
	});
});

describe("armsOf", () => {
	it("has an arm a level, clockwise from the top, and none for what is not judged", () => {
		expect(armsOf({ high: 2, medium: 3, low: 5, unjudged: 1 })).toEqual([
			{ name: "High", value: 2 },
			{ name: "Medium", value: 3 },
			{ name: "Low", value: 5 },
		]);
	});
});

describe("weightHelp", () => {
	const cases: [number, string][] = [
		[11, "Of their 11 activities, as Claude judged each."],
		[1, "Of their 1 activity, as Claude judged each."],
		[0, "Claude hasn't judged any activity of theirs yet."],
	];
	it.each(cases)("says %d as %j", (total, text) => {
		expect(weightHelp(total)).toBe(text);
	});
});

describe("activitiesText", () => {
	const cases: [number, string][] = [
		[0, "No activities"],
		[1, "1 activity"],
		[1332, "1,332 activities"],
	];
	it.each(cases)("says %d as %j", (value, text) => {
		expect(activitiesText(value)).toBe(text);
	});
});
