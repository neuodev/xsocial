// The arithmetic of picking a moment (when.tsx), apart from its screen, so it is tested on its
// own. Every day and time is the computer's, in its time zone: "2026-10-27" is that day there,
// "09:00" that time of it.

// A moment worth offering at once: what it is, in words, and when.
export type Quick = { label: string; at: number };

// The morning and the afternoon a quick moment falls at.
const MORNING = 9;
const AFTERNOON = 13;

// A moment's day: 1772373600000 → "2026-03-01" (where it is 14:00 that day).
export function dayOf(at: number): string {
	const moment = new Date(at);
	return [moment.getFullYear(), pad(moment.getMonth() + 1), pad(moment.getDate())].join("-");
}

// A moment's time of day, to the minute: 1772373600000 → "14:00".
export function timeOf(at: number): string {
	const moment = new Date(at);
	return `${pad(moment.getHours())}:${pad(moment.getMinutes())}`;
}

// The moment a day and a time of it make; null when either isn't one.
//
// | day          | time    | moment                     |
// | ------------ | ------- | -------------------------- |
// | "2026-10-27" | "09:00" | 27 Oct 2026, 09:00, here   |
// | "2026-10-27" | ""      | null                       |
// | "27/10/2026" | "09:00" | null                       |
export function momentOf(day: string, time: string): number | null {
	const date = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
	const clock = /^(\d{2}):(\d{2})$/.exec(time);
	if (date === null || clock === null) return null;
	const [year, month, dayOfMonth] = date.slice(1).map(Number);
	const [hours, minutes] = clock.slice(1).map(Number);
	if (year === undefined || month === undefined || dayOfMonth === undefined) return null;
	if (hours === undefined || minutes === undefined) return null;
	return new Date(year, month - 1, dayOfMonth, hours, minutes).getTime();
}

// A month's days, as a calendar shows them: a row a week, Monday first, the days of the weeks
// around it that fall in other months left empty (null).
//
//   "2026-10" (it starts on a Thursday, ends on a Saturday) →
//   [null, null, null, "2026-10-01", "2026-10-02", "2026-10-03", "2026-10-04"],
//   …
//   ["2026-10-26", …, "2026-10-31", null]
export function weeksOf(month: string): (string | null)[][] {
	const [year, number] = month.split("-").map(Number);
	if (year === undefined || number === undefined) return [];
	const first = new Date(year, number - 1, 1);
	const length = new Date(year, number, 0).getDate();
	// How many days of the week before the 1st: Monday 0, … Sunday 6.
	const before = (first.getDay() + 6) % 7;
	const cells: (string | null)[] = [
		...Array.from({ length: before }, () => null),
		...Array.from({ length }, (_, at) => `${month}-${pad(at + 1)}`),
	];
	while (cells.length % 7 !== 0) cells.push(null);
	return Array.from({ length: cells.length / 7 }, (_, week) => cells.slice(week * 7, week * 7 + 7));
}

// The month `by` months from `month`: "2026-12" and 1 → "2027-01"; "2026-01" and −1 → "2025-12".
export function shifted(month: string, by: number): string {
	const [year, number] = month.split("-").map(Number);
	if (year === undefined || number === undefined) return month;
	const moved = new Date(year, number - 1 + by, 1);
	return `${moved.getFullYear()}-${pad(moved.getMonth() + 1)}`;
}

// The day `by` days from `day`, across months and years: "2026-10-31" and 1 → "2026-11-01";
// "2026-01-01" and −1 → "2025-12-31".
export function daysOn(day: string, by: number): string {
	const [year, month, date] = day.split("-").map(Number);
	if (year === undefined || month === undefined || date === undefined) return day;
	return dayOf(new Date(year, month - 1, date + by).getTime());
}

// The week holding `day`, Monday first: "2026-10-28" (a Wednesday) → "2026-10-26", …
// "2026-11-01".
export function weekOf(day: string): string[] {
	const [year, month, date] = day.split("-").map(Number);
	if (year === undefined || month === undefined || date === undefined) return [];
	// Days since the Monday: Monday 0, … Sunday 6.
	const since = (new Date(year, month - 1, date).getDay() + 6) % 7;
	const monday = daysOn(day, -since);
	return Array.from({ length: 7 }, (_, at) => daysOn(monday, at));
}

// The month a day is in: "2026-10-27" → "2026-10".
export function monthOf(day: string): string {
	return day.slice(0, 7);
}

// The moments worth offering at once from `now`: tomorrow morning and afternoon, and next
// Monday morning (the Monday after tomorrow's, so never the same day as tomorrow).
//
//   now Sat 24 Oct 2026, 15:00 →
//   Tomorrow morning    Sun 25 Oct, 09:00
//   Tomorrow afternoon  Sun 25 Oct, 13:00
//   Monday morning      Mon 26 Oct, 09:00
export function quickOf(now: number): Quick[] {
	const today = new Date(now);
	const tomorrow = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1);
	// Days from tomorrow to the Monday after it: Sunday 1, Monday 7, Tuesday 6.
	const ahead = (8 - tomorrow.getDay()) % 7;
	const toMonday = ahead === 0 ? 7 : ahead;
	const monday = new Date(
		tomorrow.getFullYear(),
		tomorrow.getMonth(),
		tomorrow.getDate() + toMonday,
	);
	return [
		{ label: "Tomorrow morning", at: atHour(tomorrow, MORNING) },
		{ label: "Tomorrow afternoon", at: atHour(tomorrow, AFTERNOON) },
		{ label: "Monday morning", at: atHour(monday, MORNING) },
	];
}

function atHour(day: Date, hour: number): number {
	return new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour).getTime();
}

// A number of one or two digits as two: 3 → "03".
function pad(value: number): string {
	return String(value).padStart(2, "0");
}
