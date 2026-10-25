import type { BestTime, Span, Weekday } from "@/api";

// What Insights shows in words: its period, a best time, the groups of what works, and rates as
// percentages. Pure, so each is tested without a window.

// The periods to pick from, in days, the first the default.
export const PERIODS = [30, 90] as const;

export type Period = (typeof PERIODS)[number];

const DAY = 24 * 60 * 60 * 1000;

// The `days` up to `now`, as the API reads a period: 30 days to 25 Oct 2026 00:00 →
// 25 Sep 00:00 to 25 Oct 00:00.
export function spanOf(days: Period, now: number): Span {
	return { after: now - days * DAY, before: now };
}

// A rate as a percentage to a tenth: 0.0413 → "4.1%", 0.05 → "5.0%", 0 → "0.0%".
export function percent(rate: number): string {
	return `${(rate * 100).toFixed(1)}%`;
}

const WEEKDAY_NAMES: Record<Weekday, string> = {
	monday: "Mondays",
	tuesday: "Tuesdays",
	wednesday: "Wednesdays",
	thursday: "Thursdays",
	friday: "Fridays",
	saturday: "Saturdays",
	sunday: "Sundays",
};

const hourFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric" });

// A channel's best time in words, or how far it is from having one.
//
// | best time                               | says                                        |
// | --------------------------------------- | ------------------------------------------- |
// | Tuesday 9, 4.1% over 3 posts            | Tuesdays, 9 AM · 4.1% over 3 posts          |
// | none, 4 posts counted                   | Not enough yet: 4 of 10 posts a week old    |
// | none, 12 counted (no time with 3 posts) | Not enough yet: no time with 3 posts        |
export function bestTimeOf(time: BestTime): string {
	const best = time.best;
	if (best === null && time.counted < 10) {
		return `Not enough yet: ${time.counted} of 10 posts a week old`;
	}
	if (best === null) return "Not enough yet: no time with 3 posts";
	const hour = hourFormat.format(new Date(2026, 0, 5, best.hour));
	return `${WEEKDAY_NAMES[best.weekday]}, ${hour} · ${percent(best.rate)} over ${best.posts} posts`;
}

// The comparisons of what works, each with its title and its groups' names; a tag goes by its
// own name.
export type Kind = "formats" | "tags" | "lengths" | "sources";

const GROUP_NAMES: Record<Kind, Record<string, string>> = {
	formats: { text: "Text only", image: "Images", video: "Videos", document: "Documents" },
	tags: {},
	lengths: { short: "Short", medium: "Medium", long: "Long" },
	sources: { ref: "From a ref", own: "Your own" },
};

// A group's name: "document" among formats → "Documents"; a tag's own name, "Hiring".
export function groupName(kind: Kind, key: string): string {
	const name = GROUP_NAMES[kind][key];
	if (name === undefined) return key;
	return name;
}
