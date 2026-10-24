import { describe, expect, it } from "vitest";

import type { Listed } from "@/api";
import { movedTo, onDay, rowsOf, spanOf, stepped } from "@/components/content/drafts/days";

// A moment here, in the computer's time zone, as the calendar reads them.
function at(month: number, day: number, hour = 0, minute = 0): number {
	return new Date(2026, month - 1, day, hour, minute).getTime();
}

function post(id: string, scheduledAt: number | null): Listed {
	return {
		id,
		status: "scheduled",
		content: id,
		channels: [],
		scheduledAt,
		media: 0,
		createdAt: 0,
		updatedAt: 0,
		ideaId: null,
		tags: [],
	};
}

describe("the calendar", () => {
	it("shows a week's seven days, or a month's weeks", () => {
		expect(rowsOf("week", "2026-10-28")).toEqual([
			[
				"2026-10-26",
				"2026-10-27",
				"2026-10-28",
				"2026-10-29",
				"2026-10-30",
				"2026-10-31",
				"2026-11-01",
			],
		]);
		const month = rowsOf("month", "2026-10-28");
		expect(month).toHaveLength(5);
		expect(month.at(0)?.at(3)).toBe("2026-10-01");
	});

	it("reads its days' posts, midnight to midnight", () => {
		expect(spanOf("week", "2026-10-28")).toEqual({
			after: at(10, 26),
			before: at(11, 2) - 1,
		});
		expect(spanOf("month", "2026-10-28")).toEqual({
			after: at(10, 1),
			before: at(11, 1) - 1,
		});
	});

	it("steps a week or a month", () => {
		expect(stepped("week", "2026-10-28", 1)).toBe("2026-11-04");
		expect(stepped("month", "2026-10-28", -1)).toBe("2026-09-01");
		expect(stepped("month", "2026-12-15", 1)).toBe("2027-01-01");
	});

	it("puts each post on its day, soonest first", () => {
		const posts = [post("b", at(10, 27, 13)), post("a", at(10, 27, 9)), post("c", at(10, 28, 9))];
		expect(onDay(posts, "2026-10-27").map((each) => each.id)).toEqual(["a", "b"]);
		expect(onDay([post("d", null)], "2026-10-27")).toEqual([]);
	});

	it("moves a post to another day at its time", () => {
		expect(movedTo(at(10, 27, 9, 30), "2026-10-29")).toBe(at(10, 29, 9, 30));
		expect(movedTo(null, "2026-10-29")).toBeNull();
	});
});
