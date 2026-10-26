import type { IssuePriority, IssueStatus, ProjectStatus } from "@/api";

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

export const PROJECT_STATUS_NAMES: Record<ProjectStatus, string> = {
	backlog: "Backlog",
	planned: "Planned",
	"in-progress": "In Progress",
	completed: "Completed",
	canceled: "Canceled",
};

// A project's status as Linear draws it, in the issues' circles: the same stage, the same mark.
//
// | project     | drawn as an issue's |
// | ----------- | ------------------- |
// | backlog     | backlog (dashed)    |
// | planned     | todo (a ring)       |
// | in-progress | in-progress (half)  |
// | completed   | done (a check)      |
// | canceled    | canceled (a cross)  |
const PROJECT_CIRCLES: Record<ProjectStatus, IssueStatus> = {
	backlog: "backlog",
	planned: "todo",
	"in-progress": "in-progress",
	completed: "done",
	canceled: "canceled",
};

export function ProjectStatusIcon({ status }: { status: ProjectStatus }) {
	return <StatusIcon status={PROJECT_CIRCLES[status]} />;
}

// How far an issue's sub-issues are, as Linear marks a parent: a ring filling clockwise from the
// top with the share done, full and blue once all are.
//
//   0 of 3 → an empty ring; 1 of 3 → a third filled (◔); 3 of 3 → full, in link blue
//
// The pie's edge is at the angle of the share: 1 of 4 → 90° → (7 + 3.5 sin 90°, 7 − 3.5 cos 90°)
// = (10.5, 7); past half, SVG's large-arc flag draws the long way round.
export function ProgressIcon({ done, total }: { done: number; total: number }) {
	const share = total === 0 ? 0 : Math.min(done / total, 1);
	const tone = share === 1 ? DONE : UNDER_WAY;
	return (
		<svg viewBox="0 0 14 14" className="size-3.5 shrink-0" aria-hidden="true">
			<Ring tone={tone.ring} />
			<Pie share={share} tone={tone.pie} />
		</svg>
	);
}

// The progress ring's classes, written whole so Tailwind finds them.
const DONE = { ring: "stroke-link", pie: "fill-link" };
const UNDER_WAY = { ring: "stroke-mute", pie: "fill-mute" };

function Pie({ share, tone }: { share: number; tone: string }) {
	if (share === 0) return null;
	if (share === 1) return <circle cx="7" cy="7" r="3.5" className={tone} />;
	const angle = share * 2 * Math.PI;
	const x = 7 + 3.5 * Math.sin(angle);
	const y = 7 - 3.5 * Math.cos(angle);
	const long = share > 0.5 ? 1 : 0;
	return <path d={`M7 7 V3.5 A3.5 3.5 0 ${long} 1 ${x} ${y} Z`} className={tone} />;
}

// A priority's mark, drawn as Linear draws it, on a 16px grid, all in the body grey:
//
// | priority | drawn                                                         |
// | -------- | ------------------------------------------------------------- |
// | none     | three short dashes                                            |
// | urgent   | a rounded square, its "!" cut out of it                       |
// | high     | three rising bars                                             |
// | medium   | the same, the third faint (40%)                               |
// | low      | the same, the second and third faint                          |
//
// The bars, 3 wide with 1 rounded corners, stand on y 14 at x 1.5, 6.5 and 11.5, rising 6, 9
// and 12; a bar not reached keeps its place, faint, so the scale still shows. The dashes sit
// where the bars' feet are, 1.5 tall at y 7.25.
export function PriorityIcon({ priority }: { priority: IssuePriority }) {
	return (
		<svg viewBox="0 0 16 16" className="size-4 shrink-0 fill-body" aria-hidden="true">
			<PriorityShape priority={priority} />
		</svg>
	);
}

// How many of the three bars each priority fills.
const BARS: Record<"high" | "medium" | "low", number> = { high: 3, medium: 2, low: 1 };

// The urgent square, 14 with 2 rounded corners, and its "!" (a stem tapering from 2 to 1.5
// wide, y 4 to 9.25, and a dot of 1 about (8, 11)), cut out of it by the even-odd rule.
const URGENT =
	"M3 1H13A2 2 0 0 1 15 3V13A2 2 0 0 1 13 15H3A2 2 0 0 1 1 13V3A2 2 0 0 1 3 1Z" +
	"M7 4H9L8.75 9.25H7.25Z" +
	"M8 10A1 1 0 1 1 8 12A1 1 0 1 1 8 10Z";

function PriorityShape({ priority }: { priority: IssuePriority }) {
	if (priority === "none") {
		return (
			<>
				<rect x="1.5" y="7.25" width="3" height="1.5" rx="0.5" />
				<rect x="6.5" y="7.25" width="3" height="1.5" rx="0.5" />
				<rect x="11.5" y="7.25" width="3" height="1.5" rx="0.5" />
			</>
		);
	}
	if (priority === "urgent") return <path d={URGENT} fillRule="evenodd" />;
	const filled = BARS[priority];
	return (
		<>
			<Bar x={1.5} height={6} lit={filled >= 1} />
			<Bar x={6.5} height={9} lit={filled >= 2} />
			<Bar x={11.5} height={12} lit={filled >= 3} />
		</>
	);
}

// One bar, standing on y 14; faint (40%) when the priority doesn't reach it.
function Bar({ x, height, lit }: { x: number; height: number; lit: boolean }) {
	const faint = lit ? "" : "opacity-40";
	return <rect x={x} y={14 - height} width="3" height={height} rx="1" className={faint} />;
}
