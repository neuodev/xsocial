import { dayOf, daysOn, momentOf, monthOf, shifted, timeOf, weekOf, weeksOf } from "@xsocial/ui";

import type { Listed, Span } from "@/api";

// Scheduled's calendar's rules, apart from its screen (calendar.tsx), so they are tested on
// their own. Every day is the computer's, in its time zone: "2026-10-27" is that day there. A
// view is anchored on a day it shows (`anchor`), today at first.

// A week (Monday to Sunday) or a month (its weeks, Monday first).
export type View = "week" | "month";

export const VIEWS: View[] = ["week", "month"];

// The days a view shows, a row a week: one row for a week; a month's weeks, the days of other
// months in them left empty (null).
//
// | view  | anchor       | rows                                                    |
// | ----- | ------------ | ------------------------------------------------------- |
// | week  | "2026-10-28" | [["2026-10-26", …, "2026-11-01"]]                       |
// | month | "2026-10-28" | [[null, null, null, "2026-10-01", …], …, [… "2026-10-31", null]] |
export function rowsOf(view: View, anchor: string): (string | null)[][] {
	if (view === "week") return [weekOf(anchor)];
	return weeksOf(monthOf(anchor));
}

// The moments a view's posts are read for, both ends in: from its first day's midnight to just
// before the midnight after its last.
//
// | view  | anchor       | span                                                   |
// | ----- | ------------ | ------------------------------------------------------ |
// | week  | "2026-10-28" | Mon 26 Oct 00:00 to Sun 1 Nov 23:59:59.999             |
// | month | "2026-10-28" | Thu 1 Oct 00:00 to Sat 31 Oct 23:59:59.999             |
export function spanOf(view: View, anchor: string): Span | null {
	const first = view === "week" ? weekOf(anchor).at(0) : `${monthOf(anchor)}-01`;
	if (first === undefined) return null;
	const after = momentOf(first, "00:00");
	const next = view === "week" ? daysOn(first, 7) : `${shifted(monthOf(anchor), 1)}-01`;
	const end = momentOf(next, "00:00");
	if (after === null || end === null) return null;
	return { after, before: end - 1 };
}

// The anchor `by` weeks or months on: a week a step of 7 days; a month, the 1st of the month
// `by` on.
//
// | view  | anchor       | by | stepped      |
// | ----- | ------------ | -- | ------------ |
// | week  | "2026-10-28" | 1  | "2026-11-04" |
// | month | "2026-10-28" | −1 | "2026-09-01" |
export function stepped(view: View, anchor: string, by: number): string {
	if (view === "week") return daysOn(anchor, 7 * by);
	return `${shifted(monthOf(anchor), by)}-01`;
}

const monthTitle = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const weekTitle = new Intl.DateTimeFormat(undefined, {
	month: "short",
	day: "numeric",
	year: "numeric",
});

// What a view shows, in the calendar's header: its month ("October 2026"), or its week's first
// and last days ("Oct 26 – Nov 1, 2026").
export function titleOf(view: View, anchor: string): string {
	const span = spanOf(view, anchor);
	if (span === null) return "";
	if (view === "month") return monthTitle.format(span.after);
	return weekTitle.formatRange(span.after, span.before);
}

// The posts going out on `day`, soonest first.
export function onDay(posts: Listed[], day: string): Listed[] {
	return posts
		.filter((post) => post.scheduledAt !== null && dayOf(post.scheduledAt) === day)
		.sort((a, b) => Number(a.scheduledAt) - Number(b.scheduledAt));
}

// A post moved to `day`, at the same time of day: 27 Oct 9:00 to "2026-10-29" → 29 Oct 9:00;
// null for a post with no time.
export function movedTo(at: number | null, day: string): number | null {
	if (at === null) return null;
	return momentOf(day, timeOf(at));
}
