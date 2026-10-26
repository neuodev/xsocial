import { describe, expect, it } from "vitest";

import { dateOf, dayText, dueName, duePresets, overdue, shifted } from "@/components/issues/days";

// Monday 26 October 2026, mid-afternoon, in the computer's calendar.
const monday = new Date(2026, 9, 26, 15, 30);

describe("dayText", () => {
	it("writes the calendar day, padded", () => {
		expect(dayText(new Date(2026, 10, 2, 23, 30))).toBe("2026-11-02");
	});
});

describe("dateOf", () => {
	it("reads a day back to its start", () => {
		expect(dateOf("2026-11-02")).toEqual(new Date(2026, 10, 2));
	});

	it("reads nothing that isn't a day written in full", () => {
		expect(dateOf("2 Nov")).toBeNull();
		expect(dateOf("2026-11-2")).toBeNull();
	});
});

describe("shifted", () => {
	it("moves across a month's end", () => {
		expect(dayText(shifted(new Date(2026, 9, 30), 3))).toBe("2026-11-02");
	});
});

describe("duePresets", () => {
	it("offers today, tomorrow, Friday, next Monday and two weeks on, from a Monday", () => {
		expect(duePresets(monday)).toEqual([
			{ label: "Today", day: "2026-10-26" },
			{ label: "Tomorrow", day: "2026-10-27" },
			{ label: "End of week", day: "2026-10-30" },
			{ label: "Next week", day: "2026-11-02" },
			{ label: "In two weeks", day: "2026-11-09" },
		]);
	});

	it("takes the next Friday from a Saturday, and the Monday after a Sunday", () => {
		const saturday = duePresets(new Date(2026, 9, 31));
		const sunday = duePresets(new Date(2026, 10, 1));

		expect(saturday.at(2)?.day).toBe("2026-11-06");
		expect(saturday.at(3)?.day).toBe("2026-11-02");
		expect(sunday.at(3)?.day).toBe("2026-11-02");
	});
});

describe("dueName", () => {
	it("names the days around today in words", () => {
		expect(dueName("2026-10-26", monday)).toBe("Today");
		expect(dueName("2026-10-27", monday)).toBe("Tomorrow");
		expect(dueName("2026-10-25", monday)).toBe("Yesterday");
	});

	it("names another day by its month and day, and its year when not this one", () => {
		expect(dueName("2026-11-02", monday)).toBe(
			new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }).format(
				new Date(2026, 10, 2),
			),
		);
		expect(dueName("2027-01-04", monday)).toContain("2027");
		expect(dueName("2 Nov", monday)).toBe("2 Nov");
	});
});

describe("overdue", () => {
	it("is late only after its day", () => {
		expect(overdue("2026-10-25", monday)).toBe(true);
		expect(overdue("2026-10-26", monday)).toBe(false);
	});
});
