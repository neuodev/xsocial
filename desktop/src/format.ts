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

// The first letters of a label's first and last words, to stand in for a picture: "Jane Doe" ->
// "JD", "karim-elgazar" -> "KE", "Cher" -> "C", "سارة أحمد" -> "سأ". Words split on spaces and
// hyphens, since an unnamed lead is labelled by their slug.
export function initials(label: string): string {
	const words = label.split(/[\s-]+/).filter((word) => word !== "");
	const ends = words.filter((_, index) => index === 0 || index === words.length - 1);
	// Array.from splits by character, not UTF-16 unit, so a letter outside the BMP stays whole.
	return ends
		.map((word) => Array.from(word).at(0))
		.join("")
		.toUpperCase();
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
