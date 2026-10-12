import type { Lead } from "@/api";

// How times, people and counts read in the window. Times are milliseconds since the epoch, as
// the native side stores them, shown in the computer's own locale and time zone.

const MINUTE = 60 * 1000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto", style: "short" });

// How long ago, in the largest whole unit: "now" under a minute, then "5 min. ago",
// "3 hr. ago", "yesterday", "4 days ago". A time in the future (a clock that moved) reads "now".
export function ago(ms: number, now: number): string {
	const elapsed = Math.max(0, now - ms);
	if (elapsed < MINUTE) return relative.format(0, "second");
	if (elapsed < HOUR) return relative.format(-Math.floor(elapsed / MINUTE), "minute");
	if (elapsed < DAY) return relative.format(-Math.floor(elapsed / HOUR), "hour");
	return relative.format(-Math.floor(elapsed / DAY), "day");
}

// How long until, in the largest whole unit, rounded to the nearest: "now" under a minute (or
// past, for a time already due), then "in 40 min.", "in 3 hr.", "tomorrow", "in 2 days".
//
// | until         | reads         |
// | ------------- | ------------- |
// | -5 min        | `now`         |
// | 30 s          | `now`         |
// | 40 min        | `in 40 min.`  |
// | 2 h 40 min    | `in 3 hr.`    |
// | 26 h          | `tomorrow`    |
export function ahead(ms: number, now: number): string {
	const left = ms - now;
	if (left < MINUTE) return relative.format(0, "second");
	if (left < HOUR) return relative.format(Math.round(left / MINUTE), "minute");
	if (left < DAY) return relative.format(Math.round(left / HOUR), "hour");
	return relative.format(Math.round(left / DAY), "day");
}

const clockFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dayFormat = new Intl.DateTimeFormat(undefined, {
	weekday: "short",
	hour: "numeric",
	minute: "2-digit",
});
const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const shortDateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

// A day in the year, short: "Oct 9".
export function shortDate(ms: number): string {
	return shortDateFormat.format(ms);
}

// A local calendar date as the native side writes it, "2026-10-11", read short: "Oct 11". Read
// as local midnight, not UTC, so it never shows as the day before west of Greenwich. Anything
// else stays as it is.
export function calendarDay(day: string): string {
	const [year, month, date] = day.split("-").map(Number);
	if (year === undefined || month === undefined || date === undefined) return day;
	if ([year, month, date].some(Number.isNaN)) return day;
	return shortDateFormat.format(new Date(year, month - 1, date));
}

const countFormat = new Intl.NumberFormat();

// A count with its thousands grouped: 1240 -> "1,240".
export function count(value: number): string {
	return countFormat.format(value);
}

// US dollars to the cent: 2.481 -> "$2.48", 0 -> "$0.00".
export function dollars(value: number): string {
	return `$${value.toFixed(2)}`;
}

// The time of day: "1:00 PM".
export function clock(ms: number): string {
	return clockFormat.format(ms);
}

// A time within the coming days, with its weekday: "Sat 8:00 AM".
export function upcoming(ms: number): string {
	return dayFormat.format(ms);
}

// A full date and time: "Oct 10, 2026, 8:00 AM".
export function date(ms: number): string {
	return dateFormat.format(ms);
}

// A lead as people know them: their name once a scrape has found it, until then their profile's
// slug, "jane-doe" for https://www.linkedin.com/in/jane-doe, decoded if it is not Latin.
export function leadLabel(lead: Pick<Lead, "name" | "linkedinUrl">): string {
	if (lead.name) return lead.name;
	const slug = lead.linkedinUrl.split("/in/").at(1);
	if (slug === undefined) return lead.linkedinUrl;
	return decodeURIComponent(slug);
}

const KB = 1024;
const MB = 1024 * KB;

// A file's size, as Finder rounds it: 512 -> "512 bytes", 1536 -> "2 KB", 3.4 MB -> "3.4 MB".
export function fileSize(bytes: number): string {
	if (bytes < KB) return plural(bytes, "byte", "bytes");
	if (bytes < MB) return `${Math.round(bytes / KB)} KB`;
	return `${(bytes / MB).toFixed(1)} MB`;
}

// "1 lead", "3 leads".
export function plural(count: number, one: string, many: string): string {
	return `${count} ${count === 1 ? one : many}`;
}
