import type { ActivityCard, Importance } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { atLevel, countLevels, levelOf } from "@/panel/review/levels";

// The card of a lead's post `id`, ranked `importance` (null: not ranked yet).
function card(id: string, importance: Importance | null): ActivityCard {
	return {
		activity: {
			id,
			leadId: "l",
			leadName: "Jane Doe",
			leadUrl: "https://www.linkedin.com/in/jane-doe",
			leadPicture: null,
			kind: "post",
			url: `https://www.linkedin.com/feed/update/urn:li:activity:${id}`,
			text: "We're hiring!",
			occurredAt: 1,
			target: null,
			media: { images: [], card: null },
			summary: null,
			importance,
			tags: [],
			engagement: null,
			createdAt: 1,
			settledAt: null,
			proposalId: null,
			proposalStatus: null,
		},
		proposal: null,
		schedules: [],
		engagements: [],
		responses: [],
	};
}

const high = card("h", "high");
const unranked = card("u", null);
const medium = card("m", "medium");
const low = card("l", "low");
const cards = [high, unranked, medium, low];

const ids = (list: ActivityCard[]) => list.map((each) => each.activity.id);

describe("levelOf", () => {
	it("files an activity under the level Claude judged", () => {
		expect(levelOf(high)).toBe("high");
		expect(levelOf(low)).toBe("low");
	});

	it("files one not ranked yet under medium", () => {
		expect(levelOf(unranked)).toBe("medium");
	});
});

describe("atLevel", () => {
	it("keeps one level's cards in their order, the unranked ones with medium", () => {
		expect(ids(atLevel(cards, "high"))).toEqual(["h"]);
		expect(ids(atLevel(cards, "medium"))).toEqual(["u", "m"]);
		expect(ids(atLevel(cards, "low"))).toEqual(["l"]);
	});

	it("keeps every card for All", () => {
		expect(ids(atLevel(cards, null))).toEqual(["h", "u", "m", "l"]);
	});
});

describe("countLevels", () => {
	it("counts each level, the unranked ones with medium", () => {
		expect(countLevels(cards)).toEqual({ high: 1, medium: 2, low: 1 });
	});

	it("counts none of each when nothing waits", () => {
		expect(countLevels([])).toEqual({ high: 0, medium: 0, low: 0 });
	});
});
