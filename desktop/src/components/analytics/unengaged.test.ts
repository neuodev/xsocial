import { describe, expect, it } from "vitest";

import { activityText, unengagedHelp } from "@/components/analytics/unengaged";

function funnel(active: number, engaged: number) {
	return { listed: 1332, active, engaged, responded: 0 };
}

describe("unengagedHelp", () => {
	it("says there is no one to engage with when no lead was active", () => {
		expect(unengagedHelp({ funnel: funnel(0, 0), shown: 0, days: 30 })).toBe(
			"None of your leads posted or commented in the last 30 days, so there's no one to engage with yet.",
		);
	});

	it("says every active lead was engaged with", () => {
		expect(unengagedHelp({ funnel: funnel(167, 167), shown: 0, days: 30 })).toBe(
			"You engaged with all 167 leads that posted or commented in the last 30 days.",
		);
	});

	it("counts the active leads not engaged with when all of them show", () => {
		expect(unengagedHelp({ funnel: funnel(167, 164), shown: 3, days: 30 })).toBe(
			"3 of the 167 leads that posted or commented in the last 30 days got no like, repost or comment from you.",
		);
	});

	it("says only the first ones show when there are more", () => {
		expect(unengagedHelp({ funnel: funnel(167, 115), shown: 10, days: 30 })).toBe(
			"52 of the 167 leads that posted or commented in the last 30 days got no like, repost or comment from you. Here are the 10 to start with.",
		);
	});

	it("says one active lead in the singular", () => {
		expect(unengagedHelp({ funnel: funnel(1, 0), shown: 1, days: 30 })).toBe(
			"1 of the 1 lead that posted or commented in the last 30 days got no like, repost or comment from you.",
		);
	});
});

describe("activityText", () => {
	it.each([
		[{ activities: 5, high: 2, medium: 1 }, "2 high, 1 medium of 5 posts and comments"],
		[{ activities: 3, high: 0, medium: 2 }, "2 medium of 3 posts and comments"],
		[{ activities: 1, high: 1, medium: 0 }, "1 high of 1 post or comment"],
		[{ activities: 4, high: 0, medium: 0 }, "4 posts and comments"],
	])("says %j as %j", (lead, text) => {
		expect(activityText(lead)).toBe(text);
	});
});
