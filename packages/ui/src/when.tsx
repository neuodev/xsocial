import { Popover as Base } from "@base-ui/react/popover";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { type ReactNode, useState } from "react";

import { Button, iconButton } from "@/button";
import { dayOf, momentOf, monthOf, type Quick, quickOf, shifted, timeOf, weeksOf } from "@/moments";
import { Tooltip } from "@/tooltip";

// How soon a moment may be picked at the least: a minute ahead, as Xsocial schedules no sooner.
const SOONEST_MS = 60_000;

// The week's days, Monday first, as the month's columns.
const WEEKDAYS = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

const monthName = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const quickWhen = new Intl.DateTimeFormat(undefined, {
	weekday: "short",
	hour: "numeric",
	minute: "2-digit",
});

// A moment to do something at, picked from a primary button's popover, Linear's "Schedule…": a
// few moments at once (tomorrow morning and afternoon, Monday morning), or a day of the month
// and a time of it, in the computer's time zone, never one passed. What else is done instead
// (`children`: "Publish now") sits at its foot.
//
//   (Schedule)
//   ┌──────────────────────────────────┐
//   │ Tomorrow morning      Sun 9:00 AM │
//   │ Tomorrow afternoon    Sun 1:00 PM │
//   │ Monday morning        Mon 9:00 AM │
//   │ ──────────────────────────────── │
//   │ ‹       October 2026          ›  │
//   │ Mo Tu We Th Fr Sa Su             │
//   │           1  2  3  4             │
//   │  …      (27) …                   │
//   │ [09:00]                (Schedule) │
//   │ ──────────────────────────────── │
//   │ children                         │
//   └──────────────────────────────────┘
//
// Given an `icon`, the button is the primary icon button instead, its label and `hint` in its
// tooltip: (🗓) for Reschedule, in a bar of icons.
export function WhenPicker({
	label,
	hint,
	icon,
	at,
	now,
	onPick,
	disabled = false,
	children,
}: {
	// The button's and the pick's words: "Schedule", "Reschedule".
	label: string;
	// What it does, under the label in an icon's tooltip: "Pick another moment, or publish now."
	hint?: string;
	icon?: ReactNode;
	// The moment already picked, the picker opening on it; null for none, opening on tomorrow.
	at: number | null;
	// The time now, which no pick may come before.
	now: number;
	onPick: (at: number) => void;
	disabled?: boolean;
	children?: ReactNode;
}) {
	const [open, setOpen] = useState(false);
	const pick = (moment: number) => {
		setOpen(false);
		onPick(moment);
	};
	return (
		<Base.Root open={open} onOpenChange={(next) => setOpen(next)}>
			<Trigger label={label} hint={hint} icon={icon} disabled={disabled} />
			<Base.Portal>
				<Base.Positioner align="end" sideOffset={6} className="z-50 outline-none">
					<Base.Popup
						onPointerDown={(event) => event.stopPropagation()}
						className="flex w-72 flex-col rounded-md border border-hairline bg-canvas-elevated text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.24)] outline-none"
					>
						<Base.Title className="sr-only">{label}</Base.Title>
						<Picking label={label} at={at} now={now} onPick={pick} />
						<Foot>{children}</Foot>
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

// The button opening the picker: the primary pill with its label, or the primary icon button
// with the label in its tooltip. The tooltip's trigger renders the popover's, so one button
// both shows the tooltip on hover and opens the picker on a press.
function Trigger({
	label,
	hint,
	icon,
	disabled,
}: {
	label: string;
	hint: string | undefined;
	icon: ReactNode;
	disabled: boolean;
}) {
	if (icon === undefined) {
		return (
			<Base.Trigger disabled={disabled} render={<Button variant="primary" disabled={disabled} />}>
				{label}
			</Base.Trigger>
		);
	}
	return (
		<Tooltip label={label} hint={hint}>
			<Base.Trigger
				aria-label={label}
				disabled={disabled}
				className={iconButton({ tone: "primary" })}
			>
				{icon}
			</Base.Trigger>
		</Tooltip>
	);
}

// The picker's body: the quick moments, then the month and a time. It starts on the moment
// already picked, else on tomorrow at 9:00.
function Picking({
	label,
	at,
	now,
	onPick,
}: {
	label: string;
	at: number | null;
	now: number;
	onPick: (at: number) => void;
}) {
	const quick = quickOf(now);
	const start = startOf(at, quick);
	const [day, setDay] = useState(dayOf(start));
	const [time, setTime] = useState(timeOf(start));
	const [month, setMonth] = useState(monthOf(dayOf(start)));
	const picked = momentOf(day, time);
	const ahead = picked !== null && picked >= now + SOONEST_MS;
	return (
		<>
			<ul className="flex flex-col p-1">
				{quick.map((moment) => (
					<QuickRow key={moment.label} moment={moment} onPick={onPick} />
				))}
			</ul>
			<div className="flex flex-col gap-2 border-hairline border-t p-3">
				<MonthBar month={month} onMonth={setMonth} />
				<Days month={month} day={day} today={dayOf(now)} onDay={setDay} />
				<div className="flex items-center gap-2 pt-1">
					<input
						type="time"
						aria-label="Time"
						value={time}
						onChange={(event) => setTime(event.currentTarget.value)}
						className="h-8 min-w-0 flex-1 rounded-sm border border-hairline bg-transparent px-2 text-body-md text-ink tabular-nums focus:border-mute focus:outline-none"
					/>
					<Button
						variant="primary"
						disabled={!ahead}
						onClick={() => {
							if (picked !== null) onPick(picked);
						}}
					>
						{label}
					</Button>
				</div>
				<Passed ahead={ahead} />
			</div>
		</>
	);
}

// Where the picker opens: the moment already picked; else the first quick one (tomorrow at
// 9:00).
function startOf(at: number | null, quick: Quick[]): number {
	if (at !== null) return at;
	const first = quick.at(0);
	if (first === undefined) return Date.now();
	return first.at;
}

// One quick moment: what it is, and when, in grey.
//
//   Tomorrow morning                Sun 9:00 AM
function QuickRow({ moment, onPick }: { moment: Quick; onPick: (at: number) => void }) {
	return (
		<li>
			<button
				type="button"
				onClick={() => onPick(moment.at)}
				className="flex h-8 w-full cursor-pointer items-center justify-between gap-3 rounded-sm px-2 text-start hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
			>
				<span>{moment.label}</span>
				<span className="text-body-sm text-faint tabular-nums">{quickWhen.format(moment.at)}</span>
			</button>
		</li>
	);
}

// The month shown, and the months before and after it.
//
//   ‹        October 2026        ›
function MonthBar({ month, onMonth }: { month: string; onMonth: (month: string) => void }) {
	const [year, number] = month.split("-").map(Number);
	const name = monthName.format(new Date(Number(year), Number(number) - 1, 1));
	return (
		<div className="flex items-center justify-between">
			<StepButton label="The month before" onPress={() => onMonth(shifted(month, -1))}>
				<ChevronLeft aria-hidden="true" className="size-4" />
			</StepButton>
			<span className="text-label-sm text-ink">{name}</span>
			<StepButton label="The month after" onPress={() => onMonth(shifted(month, 1))}>
				<ChevronRight aria-hidden="true" className="size-4" />
			</StepButton>
		</div>
	);
}

function StepButton({
	label,
	onPress,
	children,
}: {
	label: string;
	onPress: () => void;
	children: ReactNode;
}) {
	return (
		<button
			type="button"
			aria-label={label}
			onClick={onPress}
			className="flex size-7 cursor-pointer items-center justify-center rounded-sm text-mute hover:bg-hairline-soft hover:text-ink"
		>
			{children}
		</button>
	);
}

// The month's days, a row a week, Monday first: the day picked filled, today ringed, the days
// passed too faint to press.
function Days({
	month,
	day,
	today,
	onDay,
}: {
	month: string;
	day: string;
	today: string;
	onDay: (day: string) => void;
}) {
	return (
		<table aria-label="Days" className="w-full table-fixed border-separate border-spacing-y-0.5">
			<thead>
				<tr className="text-body-sm text-faint">
					{WEEKDAYS.map((name) => (
						<th key={name} scope="col" className="font-normal">
							{name}
						</th>
					))}
				</tr>
			</thead>
			<tbody>
				{weeksOf(month).map((week) => (
					<tr key={week.join()}>
						{week.map((cell, at) => (
							<Cell
								key={cellKey(cell, `${month}:${at}`)}
								cell={cell}
								picked={cell === day}
								today={cell === today}
								passed={cell !== null && cell < today}
								onDay={onDay}
							/>
						))}
					</tr>
				))}
			</tbody>
		</table>
	);
}

// A cell's key: its day; for an empty one (another month's day), its place in the grid.
function cellKey(cell: string | null, place: string): string {
	if (cell === null) return place;
	return cell;
}

// A day's look: picked, filled in ink; today, ringed; passed, faint; any other, plain.
function cellLook({ picked, today, passed }: { picked: boolean; today: boolean; passed: boolean }) {
	const base =
		"mx-auto flex size-8 items-center justify-center rounded-full text-body-sm tabular-nums transition-colors";
	if (picked) return `${base} cursor-pointer bg-primary text-on-primary`;
	if (passed) return `${base} cursor-default text-faint`;
	if (today) return `${base} cursor-pointer ring-1 ring-hairline hover:bg-hairline-soft`;
	return `${base} cursor-pointer text-ink hover:bg-hairline-soft`;
}

// One day of the grid, by its number; an empty cell for a day of another month.
function Cell({
	cell,
	picked,
	today,
	passed,
	onDay,
}: {
	cell: string | null;
	picked: boolean;
	today: boolean;
	passed: boolean;
	onDay: (day: string) => void;
}) {
	if (cell === null) return <td />;
	return (
		<td>
			<button
				type="button"
				disabled={passed}
				aria-pressed={picked}
				aria-label={cell}
				onClick={() => onDay(cell)}
				className={cellLook({ picked, today, passed })}
			>
				{Number(cell.slice(8))}
			</button>
		</td>
	);
}

// A word under the time once it has passed, or comes too soon.
function Passed({ ahead }: { ahead: boolean }) {
	if (ahead) return null;
	return <p className="text-body-sm text-mute">Pick a time at least a minute ahead.</p>;
}

// What is done instead, under a hairline; nothing without it.
function Foot({ children }: { children: ReactNode }) {
	if (children === undefined || children === null) return null;
	return <div className="border-hairline border-t p-1">{children}</div>;
}
