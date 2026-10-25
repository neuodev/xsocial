import { describe, expect, it } from "vitest";

import {
	ahead,
	bareUrl,
	calendarDay,
	dollars,
	fileSize,
	lasted,
	leadLabel,
	plural,
} from "@/format";

describe("lasted", () => {
	it("says how long something took, to the minute", () => {
		const minute = 60_000;
		expect(lasted(0, 40_000)).toBe("under a minute");
		expect(lasted(0, 4 * minute + 20_000)).toBe("4 min");
		expect(lasted(0, 65 * minute)).toBe("1 h 5 min");
		expect(lasted(0, 120 * minute)).toBe("2 h");
	});
});

describe("bareUrl", () => {
	it("drops an address's scheme, www. and closing slash", () => {
		expect(bareUrl("https://www.linkedin.com/in/nada/")).toBe("linkedin.com/in/nada");
		expect(bareUrl("http://acme.com/a")).toBe("acme.com/a");
	});
});

const MINUTE = 60 * 1000;

describe("ahead", () => {
	const now = Date.UTC(2026, 9, 10, 12);

	it.each([
		[-5 * MINUTE, "now"],
		[30 * 1000, "now"],
		[40 * MINUTE, "in 40 min."],
		[160 * MINUTE, "in 3 hr."],
		[26 * 60 * MINUTE, "tomorrow"],
		[3 * 24 * 60 * MINUTE, "in 3 days"],
	])("reads %i ms ahead as %s", (left, expected) => {
		expect(ahead(now + left, now)).toBe(expected);
	});
});

describe("leadLabel", () => {
	it("prefers the name a scrape found", () => {
		expect(
			leadLabel({ name: "Jane Doe", linkedinUrl: "https://www.linkedin.com/in/jane-doe" }),
		).toBe("Jane Doe");
	});

	it("falls back to the profile's slug, decoded", () => {
		expect(leadLabel({ name: null, linkedinUrl: "https://www.linkedin.com/in/jane-doe" })).toBe(
			"jane-doe",
		);
		expect(
			leadLabel({
				name: null,
				linkedinUrl: "https://www.linkedin.com/in/%D8%B3%D8%A7%D8%B1%D8%A9",
			}),
		).toBe("سارة");
	});
});

describe("plural", () => {
	it("picks the word for the count", () => {
		expect(plural(1, "lead", "leads")).toBe("1 lead");
		expect(plural(0, "lead", "leads")).toBe("0 leads");
		expect(plural(3, "lead", "leads")).toBe("3 leads");
	});
});

describe("fileSize", () => {
	it.each([
		[1, "1 byte"],
		[512, "512 bytes"],
		[1536, "2 KB"],
		[3.4 * 1024 * 1024, "3.4 MB"],
	])("reads %i bytes as %s", (bytes, expected) => {
		expect(fileSize(bytes)).toBe(expected);
	});
});

describe("calendarDay", () => {
	it("reads a native date as its own local day", () => {
		expect(calendarDay("2026-10-11")).toBe(
			new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }).format(
				new Date(2026, 9, 11),
			),
		);
	});

	it.each(["", "soon", "2026-xx-11"])("keeps %j as it is", (day) => {
		expect(calendarDay(day)).toBe(day);
	});
});

describe("dollars", () => {
	it.each([
		[2.481, "$2.48"],
		[0, "$0.00"],
		[12, "$12.00"],
	])("writes %d as %s", (value, expected) => {
		expect(dollars(value)).toBe(expected);
	});
});
