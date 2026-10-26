// Due days, as the API writes them ("2026-11-02": a day of the calendar, no hour), read and
// named in the computer's own calendar, Linear-style: "Today", "Tomorrow", "Nov 2".

const short = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const long = new Intl.DateTimeFormat(undefined, {
	month: "short",
	day: "numeric",
	year: "numeric",
});

// The day `date` falls on, as the API writes one.
//
//   2 Nov 2026, 23:30 → "2026-11-02"
export function dayText(date: Date): string {
	const month = String(date.getMonth() + 1).padStart(2, "0");
	const day = String(date.getDate()).padStart(2, "0");
	return `${date.getFullYear()}-${month}-${day}`;
}

// The start of the day `text` names, in the computer's calendar; null for a text that isn't a
// day written so.
//
//   "2026-11-02" → 2 Nov 2026, 00:00; "2 Nov" → null
export function dateOf(text: string): Date | null {
	const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
	if (match === null) return null;
	const [year, month, day] = match.slice(1).map(Number);
	if (year === undefined || month === undefined || day === undefined) return null;
	return new Date(year, month - 1, day);
}

// `days` after `date` (before, when negative), at the same hour.
//
//   Fri 30 Oct, 3 → Mon 2 Nov
export function shifted(date: Date, days: number): Date {
	return new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);
}

// The quick due days Linear offers first, from `today`:
//
// | name          | today Mon 26 Oct | today Sat 31 Oct |
// | ------------- | ---------------- | ---------------- |
// | Today         | Mon 26 Oct       | Sat 31 Oct       |
// | Tomorrow      | Tue 27 Oct       | Sun 1 Nov        |
// | End of week   | Fri 30 Oct       | Fri 6 Nov        |
// | Next week     | Mon 2 Nov        | Mon 2 Nov        |
// | In two weeks  | Mon 9 Nov        | Sat 14 Nov       |
//
// End of week is the coming Friday (today, on a Friday; the next one from Saturday on); next
// week, the Monday after today.
export function duePresets(today: Date): { label: string; day: string }[] {
	// Days to the coming Friday (today, on a Friday) and to the Monday after today: getDay() is 0
	// for Sunday … 6 for Saturday.
	//   Mon (1): Friday in (5 − 1 + 7) % 7 = 4, Monday in (7 − 1) % 7 + 1 = 7
	//   Sat (6): Friday in (5 − 6 + 7) % 7 = 6, Monday in (7 − 6) % 7 + 1 = 2
	//   Sun (0): Friday in (5 − 0 + 7) % 7 = 5, Monday in (7 − 0) % 7 + 1 = 1
	const weekday = today.getDay();
	const toFriday = (5 - weekday + 7) % 7;
	const toMonday = ((7 - weekday) % 7) + 1;
	return [
		{ label: "Today", day: dayText(today) },
		{ label: "Tomorrow", day: dayText(shifted(today, 1)) },
		{ label: "End of week", day: dayText(shifted(today, toFriday)) },
		{ label: "Next week", day: dayText(shifted(today, toMonday)) },
		{ label: "In two weeks", day: dayText(shifted(today, 14)) },
	];
}

// A due day's name, from `today`: its own word for the days around it, else the month and day,
// and the year when it isn't this one's.
//
// | day          | today        | name          |
// | ------------ | ------------ | ------------- |
// | 2026-10-26   | 2026-10-26   | Today         |
// | 2026-10-27   | 2026-10-26   | Tomorrow      |
// | 2026-10-25   | 2026-10-26   | Yesterday     |
// | 2026-11-02   | 2026-10-26   | Nov 2         |
// | 2027-01-04   | 2026-10-26   | Jan 4, 2027   |
// | "2 Nov"      | any          | 2 Nov         |
export function dueName(day: string, today: Date): string {
	const date = dateOf(day);
	if (date === null) return day;
	if (day === dayText(today)) return "Today";
	if (day === dayText(shifted(today, 1))) return "Tomorrow";
	if (day === dayText(shifted(today, -1))) return "Yesterday";
	if (date.getFullYear() !== today.getFullYear()) return long.format(date);
	return short.format(date);
}

// Whether a due day has passed: it is before `today` (today itself is still on time).
//
//   "2026-10-25" on 2026-10-26 → true; "2026-10-26" on 2026-10-26 → false
export function overdue(day: string, today: Date): boolean {
	return day < dayText(today);
}

// When an issue was made, as its row ends with it: "Oct 26", and the year when it isn't this
// one's ("Dec 30, 2025").
export function madeName(at: number, now: Date): string {
	const date = new Date(at);
	if (date.getFullYear() !== now.getFullYear()) return long.format(date);
	return short.format(date);
}
