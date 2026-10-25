import { describe, expect, it } from "vitest";

import {
	dayOf,
	daysOn,
	momentOf,
	monthOf,
	quickOf,
	shifted,
	timeOf,
	weekOf,
	weeksOf,
} from "@/moments";

// A moment here, in the computer's time zone, as the picker reads them.
function at(year: number, month: number, day: number, hour = 0, minute = 0): number {
	return new Date(year, month - 1, day, hour, minute).getTime();
}

describe("moments", () => {
	it("reads a moment's day and time, and makes one of them", () => {
		const moment = at(2026, 3, 1, 14, 5);
		expect(dayOf(moment)).toBe("2026-03-01");
		expect(timeOf(moment)).toBe("14:05");
		expect(momentOf("2026-03-01", "14:05")).toBe(moment);
		expect(momentOf("2026-03-01", "")).toBeNull();
		expect(momentOf("01/03/2026", "14:05")).toBeNull();
	});

	it("lays a month out a week a row, Monday first", () => {
		const weeks = weeksOf("2026-10");
		expect(weeks).toHaveLength(5);
		expect(weeks.at(0)).toEqual([
			null,
			null,
			null,
			"2026-10-01",
			"2026-10-02",
			"2026-10-03",
			"2026-10-04",
		]);
		expect(weeks.at(-1)).toEqual([
			"2026-10-26",
			"2026-10-27",
			"2026-10-28",
			"2026-10-29",
			"2026-10-30",
			"2026-10-31",
			null,
		]);
	});

	it("moves a day across months, and finds its week", () => {
		expect(daysOn("2026-10-31", 1)).toBe("2026-11-01");
		expect(daysOn("2026-01-01", -1)).toBe("2025-12-31");
		expect(weekOf("2026-10-28")).toEqual([
			"2026-10-26",
			"2026-10-27",
			"2026-10-28",
			"2026-10-29",
			"2026-10-30",
			"2026-10-31",
			"2026-11-01",
		]);
		expect(weekOf("2026-11-01").at(0)).toBe("2026-10-26");
	});

	it("moves a month across years", () => {
		expect(shifted("2026-12", 1)).toBe("2027-01");
		expect(shifted("2026-01", -1)).toBe("2025-12");
		expect(monthOf("2026-10-27")).toBe("2026-10");
	});

	it("offers tomorrow's morning and afternoon, and the Monday after tomorrow", () => {
		// Saturday 24 October: tomorrow is Sunday, and Monday the 26th.
		expect(quickOf(at(2026, 10, 24, 15))).toEqual([
			{ label: "Tomorrow morning", at: at(2026, 10, 25, 9) },
			{ label: "Tomorrow afternoon", at: at(2026, 10, 25, 13) },
			{ label: "Monday morning", at: at(2026, 10, 26, 9) },
		]);
		// Sunday 25 October: tomorrow is Monday, so the Monday after is a week on.
		expect(quickOf(at(2026, 10, 25, 15)).at(2)).toEqual({
			label: "Monday morning",
			at: at(2026, 11, 2, 9),
		});
	});
});
