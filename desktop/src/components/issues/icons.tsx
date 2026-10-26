import type { IssuePriority, IssueStatus } from "@/api";

// An issue's status and priority as Linear draws them, 14px, in DESIGN.md's tokens so they read
// in light and dark alike: colour only where it says something (under way, in review, done),
// the rest in the grey ladder.

export const STATUS_NAMES: Record<IssueStatus, string> = {
	backlog: "Backlog",
	todo: "Todo",
	"in-progress": "In Progress",
	"in-review": "In Review",
	done: "Done",
	canceled: "Canceled",
};

export const PRIORITY_NAMES: Record<IssuePriority, string> = {
	none: "No priority",
	urgent: "Urgent",
	high: "High",
	medium: "Medium",
	low: "Low",
};

// A status's circle, filling clockwise as the work moves on:
//
// | status      | drawn                                   | colour  |
// | ----------- | --------------------------------------- | ------- |
// | backlog     | a dashed ring                           | mute    |
// | todo        | a ring                                  | mute    |
// | in-progress | a ring, its right half filled           | warning |
// | in-review   | a ring, three quarters filled           | link    |
// | done        | a filled disc with a check              | link    |
// | canceled    | a filled disc with a cross              | mute    |
//
// The ring is r 6 about (7, 7), its stroke 1.5; the fill inside it r 3.5, so a hairline of the
// card shows between the two, as Linear's does. Its quarters start at the top (7, 3.5).
export function StatusIcon({ status }: { status: IssueStatus }) {
	return (
		<svg viewBox="0 0 14 14" className="size-3.5 shrink-0" aria-hidden="true">
			<StatusShape status={status} />
		</svg>
	);
}

function StatusShape({ status }: { status: IssueStatus }) {
	if (status === "backlog") return <Ring tone="stroke-mute" dashed />;
	if (status === "todo") return <Ring tone="stroke-mute" />;
	if (status === "in-progress") {
		return (
			<>
				<Ring tone="stroke-warning" />
				<path d="M7 7 V3.5 A3.5 3.5 0 0 1 7 10.5 Z" className="fill-warning" />
			</>
		);
	}
	if (status === "in-review") {
		return (
			<>
				<Ring tone="stroke-link" />
				<path d="M7 7 V3.5 A3.5 3.5 0 1 1 3.5 7 Z" className="fill-link" />
			</>
		);
	}
	if (status === "done") {
		return (
			<>
				<circle cx="7" cy="7" r="6.75" className="fill-link" />
				<path
					d="M4.25 7.25 L6.25 9.25 L9.75 5.25"
					fill="none"
					strokeWidth="1.5"
					strokeLinecap="round"
					strokeLinejoin="round"
					className="stroke-white"
				/>
			</>
		);
	}
	return (
		<>
			<circle cx="7" cy="7" r="6.75" className="fill-mute" />
			<path
				d="M5 5 L9 9 M9 5 L5 9"
				strokeWidth="1.5"
				strokeLinecap="round"
				className="stroke-white"
			/>
		</>
	);
}

function Ring({ tone, dashed = false }: { tone: string; dashed?: boolean }) {
	return (
		<circle
			cx="7"
			cy="7"
			r="6"
			fill="none"
			strokeWidth="1.5"
			strokeDasharray={dashed ? "1.4 1.75" : undefined}
			className={tone}
		/>
	);
}

// A priority's mark, as Linear's:
//
// | priority | drawn                                         |
// | -------- | --------------------------------------------- |
// | none     | three dashes, mute                            |
// | urgent   | a warning square holding "!"                  |
// | high     | three rising bars, all in body grey           |
// | medium   | the same, the first two in body grey          |
// | low      | the same, the first in body grey              |
//
// The bars, 3 wide, stand on y 12.5 at x 1.5, 5.5 and 9.5, rising 4, 7 and 10: the ones not
// reached in the hairline, so the scale still shows.
export function PriorityIcon({ priority }: { priority: IssuePriority }) {
	return (
		<svg viewBox="0 0 14 14" className="size-3.5 shrink-0" aria-hidden="true">
			<PriorityShape priority={priority} />
		</svg>
	);
}

// How many of the three bars each priority fills.
const BARS: Record<"high" | "medium" | "low", number> = { high: 3, medium: 2, low: 1 };

function PriorityShape({ priority }: { priority: IssuePriority }) {
	if (priority === "none") {
		return (
			<path
				d="M2 7 H3.5 M6.25 7 H7.75 M10.5 7 H12"
				strokeWidth="1.5"
				strokeLinecap="round"
				className="stroke-mute"
			/>
		);
	}
	if (priority === "urgent") {
		return (
			<>
				<rect x="1" y="1" width="12" height="12" rx="3" className="fill-warning" />
				<path
					d="M7 3.75 V7.75 M7 10 V10.25"
					strokeWidth="1.75"
					strokeLinecap="round"
					className="stroke-white"
				/>
			</>
		);
	}
	const filled = BARS[priority];
	return (
		<>
			<Bar x={1.5} height={4} lit={filled >= 1} />
			<Bar x={5.5} height={7} lit={filled >= 2} />
			<Bar x={9.5} height={10} lit={filled >= 3} />
		</>
	);
}

function Bar({ x, height, lit }: { x: number; height: number; lit: boolean }) {
	const tone = lit ? "fill-body" : "fill-hairline";
	return <rect x={x} y={12.5 - height} width="3" height={height} rx="1" className={tone} />;
}
