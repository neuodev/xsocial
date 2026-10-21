import { cva } from "class-variance-authority";

// A day of a Calendar: its local date, "2026-10-12", and how many things happened on it.
export type CalendarDay = { date: string; count: number };

// A square of the grid: its day, its count and how dark it is drawn, from 0 (none) to 4 (the
// busiest days); null past `today`, where the last week has not happened yet.
export type Cell = { date: string; count: number; level: Level } | null;

type Level = 0 | 1 | 2 | 3 | 4;

// How big a square is and the gap between squares, in pixels.
const SIZE = 10;
const GAP = 3;
const STEP = SIZE + GAP;

// The room the weekday labels take on the left, and the month labels on top.
const LEFT = 28;
const TOP = 16;

// A square by how busy its day was: the soft grey for none, then the accent blue, deeper as the
// day is busier, so the eye finds the busiest days first.
const square = cva("", {
	variants: {
		level: {
			0: "fill-hairline-soft",
			1: "fill-link/25",
			2: "fill-link/50",
			3: "fill-link/75",
			4: "fill-link",
		},
	},
});

const monthFormat = new Intl.DateTimeFormat(undefined, { month: "short" });
const dayFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

// A year of days as GitHub draws contributions: a column a week, Sunday at the top and Saturday
// at the bottom, each day a square shaded by how many things happened on it, the months named on
// top and Mon, Wed and Fri on the left, and under it a key from less to more. Hovering a square
// says its day and count. `first` is the first column's Sunday, `today` the last day drawn,
// `days` the days with a count (the others had none), and `format` writes a count with what it
// counts ("3 posts and comments").
//
//        Oct  Nov        Dec  …
//   Mon  ▢▢▢▣▢▢▢▢▢▢▢▢▢▢▢▢▢▢
//   Wed  ▢▣▢▢▢▢▢■▢▢▢▢▢▢▢▢▢▢
//   Fri  ▢▢▢▢▢▢▢▢▢▢▢▣▢▢▢▢▢
//                               Less ▢▣▣■■ More
export function Calendar({
	first,
	today,
	days,
	format,
	label,
}: {
	first: string;
	today: string;
	days: readonly CalendarDay[];
	format: (count: number) => string;
	label: string;
}) {
	const grid = weeks(first, today, days);
	// Each week with its column, known by its Sunday, which is never after today.
	const columns = grid.flatMap((week, column) => {
		const sunday = week.at(0);
		if (sunday === undefined || sunday === null) return [];
		return [{ week, column, sunday: sunday.date }];
	});
	const width = LEFT + grid.length * STEP;
	const height = TOP + 7 * STEP;
	// Scaled to the width it is given, squares and labels alike, so the whole year shows however
	// narrow the card: drawn at its own size, it would be cut off at the right, where this week is.
	return (
		<figure className="flex flex-col gap-2" aria-label={label}>
			<svg
				viewBox={`0 0 ${width} ${height}`}
				className="h-auto w-full max-w-full text-body-sm"
				aria-hidden
			>
				<Months grid={grid} />
				<Weekdays />
				{columns.map(({ week, column, sunday }) => (
					<Week key={sunday} week={week} column={column} format={format} />
				))}
			</svg>
			<Key />
		</figure>
	);
}

// The months' names over the weeks they start in.
function Months({ grid }: { grid: Cell[][] }) {
	return (
		<g className="fill-mute">
			{months(grid).map((month) => (
				<text key={month.column} x={LEFT + month.column * STEP} y={TOP - 5}>
					{month.name}
				</text>
			))}
		</g>
	);
}

// Mon, Wed and Fri, beside the rows of their days, as GitHub names every other row.
function Weekdays() {
	const rows = [
		{ name: "Mon", row: 1 },
		{ name: "Wed", row: 3 },
		{ name: "Fri", row: 5 },
	];
	return (
		<g className="fill-mute">
			{rows.map(({ name, row }) => (
				<text key={name} x={0} y={TOP + row * STEP + SIZE - 1}>
					{name}
				</text>
			))}
		</g>
	);
}

function Week({
	week,
	column,
	format,
}: {
	week: Cell[];
	column: number;
	format: (count: number) => string;
}) {
	// The days that came, each with its row; the days still to come have no square.
	const came = week.flatMap((cell, row) => {
		if (cell === null) return [];
		return [{ cell, row }];
	});
	return (
		<g>
			{came.map(({ cell, row }) => (
				<Square key={cell.date} cell={cell} column={column} row={row} format={format} />
			))}
		</g>
	);
}

// A day's square, its day and count shown on hover (the browser's own tooltip).
function Square({
	cell,
	column,
	row,
	format,
}: {
	cell: NonNullable<Cell>;
	column: number;
	row: number;
	format: (count: number) => string;
}) {
	return (
		<rect
			x={LEFT + column * STEP}
			y={TOP + row * STEP}
			width={SIZE}
			height={SIZE}
			rx={2}
			className={square({ level: cell.level })}
		>
			<title>{dayTitle(cell.date, cell.count, format)}</title>
		</rect>
	);
}

// "Less ▢▣▣■■ More", at the bottom right.
function Key() {
	const levels: Level[] = [0, 1, 2, 3, 4];
	return (
		<div className="flex items-center justify-end gap-1 text-body-sm text-mute">
			<span className="me-1">Less</span>
			<svg width={levels.length * STEP} height={SIZE} aria-hidden>
				{levels.map((level) => (
					<rect
						key={level}
						x={level * STEP}
						width={SIZE}
						height={SIZE}
						rx={2}
						className={square({ level })}
					/>
				))}
			</svg>
			<span className="ms-1">More</span>
		</div>
	);
}

// The grid: a column a week from `first` (a Sunday) to `today`'s week, each a Sunday-to-Saturday
// list of squares, those after `today` null.
//
// For first Sunday Oct 4, 2026 and today Tuesday Oct 13, with 2 things on Oct 5 and 4 on Oct 12:
// two columns, [Oct 4 … Oct 10] and [Oct 11, Oct 12, Oct 13, null, null, null, null]; Oct 12 at
// level 4 (the busiest), Oct 5 at 2, every other day 0.
export function weeks(first: string, today: string, days: readonly CalendarDay[]): Cell[][] {
	const start = parseDay(first);
	const end = parseDay(today);
	if (start === null || end === null || end < start) return [];
	const counts = new Map(days.map((day) => [day.date, day.count]));
	const busiest = Math.max(0, ...days.map((day) => day.count));
	const total = daysBetween(start, end) + 1;
	return Array.from({ length: Math.ceil(total / 7) }, (_, column) =>
		Array.from({ length: 7 }, (_, row): Cell => {
			const day = addDays(start, column * 7 + row);
			if (day > end) return null;
			const date = dayKey(day);
			const count = countOn(counts, date);
			return { date, count, level: level(count, busiest) };
		}),
	);
}

// How dark a day is drawn, by its count against the busiest day's: none 0, then a quarter of the
// busiest or less 1, half 2, three quarters 3, more 4.
//
// | count, busiest | level |
// | -------------- | ----- |
// | 0, 8           | 0     |
// | 1, 8           | 1     |
// | 4, 8           | 2     |
// | 6, 8           | 3     |
// | 8, 8           | 4     |
export function level(count: number, busiest: number): Level {
	if (count <= 0 || busiest <= 0) return 0;
	const quarter = Math.ceil((count / busiest) * 4);
	if (quarter <= 1) return 1;
	if (quarter === 2) return 2;
	if (quarter === 3) return 3;
	return 4;
}

// The months to name over the grid: each over the first week whose Sunday is in it, the first
// column's too; a name is left out when the next comes within two weeks, as there is no room for
// both.
//
// For columns from Sunday Oct 4 to Sunday Nov 8, 2026: Oct over column 0, Nov over column 4
// (Sunday Nov 1). For a grid opening on Sunday Sep 27: Sep is left out, Oct named over column 1.
export function months(grid: Cell[][]): { column: number; name: string }[] {
	const sundays = grid.flatMap((week, column) => {
		const sunday = week.at(0);
		if (sunday === undefined || sunday === null) return [];
		return [{ column, date: sunday.date, month: sunday.date.slice(0, 7) }];
	});
	const starts = sundays.filter(
		(sunday, index) => index === 0 || sunday.month !== sundays.at(index - 1)?.month,
	);
	return starts
		.filter((start, index) => {
			const next = starts.at(index + 1);
			return next === undefined || next.column - start.column > 2;
		})
		.map((start) => ({ column: start.column, name: monthName(start.date) }));
}

// "3 posts and comments on Oct 12, 2026", or "No posts and comments on …" with `format(0)`.
export function dayTitle(date: string, count: number, format: (count: number) => string): string {
	const day = parseDay(date);
	const when = day === null ? date : dayFormat.format(day);
	return `${format(count)} on ${when}`;
}

// A day's count; a day left out of `days` had none.
function countOn(counts: Map<string, number>, date: string): number {
	const count = counts.get(date);
	if (count === undefined) return 0;
	return count;
}

function monthName(date: string): string {
	const day = parseDay(date);
	if (day === null) return "";
	return monthFormat.format(day);
}

// "2026-10-12" as that day at local midnight; null for anything else.
function parseDay(day: string): Date | null {
	const [year, month, date] = day.split("-").map(Number);
	if (year === undefined || month === undefined || date === undefined) return null;
	if ([year, month, date].some(Number.isNaN)) return null;
	return new Date(year, month - 1, date);
}

// Days are added by the calendar, not by 24 hours, so a change of clocks never skips one.
function addDays(day: Date, days: number): Date {
	return new Date(day.getFullYear(), day.getMonth(), day.getDate() + days);
}

function daysBetween(start: Date, end: Date): number {
	const utc = (day: Date) => Date.UTC(day.getFullYear(), day.getMonth(), day.getDate());
	return Math.round((utc(end) - utc(start)) / 86_400_000);
}

function dayKey(day: Date): string {
	const month = String(day.getMonth() + 1).padStart(2, "0");
	const date = String(day.getDate()).padStart(2, "0");
	return `${day.getFullYear()}-${month}-${date}`;
}
