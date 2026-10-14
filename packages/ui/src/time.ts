// How times read in the desktop window and the extension's panel. Times are milliseconds since
// the epoch, as the desktop app stores them, shown in the computer's own locale.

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
