import {
	DndContext,
	type DragEndEvent,
	DragOverlay,
	type DragStartEvent,
	KeyboardSensor,
	useDraggable,
	useDroppable,
	useSensor,
	useSensors,
} from "@dnd-kit/core";
import { IconButton } from "@xsocial/ui";
import { CalendarDays, Plus } from "lucide-react";
import { useState } from "react";

import { api, attempt, ISSUE_STATUSES, type Issue, type IssueStatus } from "@/api";
import { BoardPointer } from "@/components/content/drag";
import { type Column, columnsOf } from "@/components/issues/columns";
import { dueName, overdue } from "@/components/issues/days";
import { PriorityIcon, STATUS_NAMES, StatusIcon } from "@/components/issues/icons";
import { memberOf, type Team } from "@/components/issues/people";
import { Initial } from "@/components/issues/pickers";
import { LabelPill, Steps } from "@/components/issues/row";

// How far the pointer moves before a press becomes a drag: less is a click, which opens the card.
const DRAG_DISTANCE = 8;

// How long a card dropped in another column shows there after its save, covering the reload it
// triggers, as the Ideas board's (content/ideas.tsx).
const SETTLE_MS = 1500;

// Linear's board view of a list's issues: a column per status it keeps, left to right, each with
// its circle, name, count and "+" to add one in it, then its cards, top to bottom. A card shows the
// issue's number and who has it, its title, then its priority, labels, due day and sub-issues;
// pressed, it opens the issue; dragged to another column (or Space on it, the arrows, Space), its
// status changes. The columns scroll sideways past the panel's width.
//
//   ○ Todo  2          +  ◔ In Progress  1    +  ◕ In Review  0   +
//   ┌───────────────────┐ ┌───────────────────┐
//   │ #42           (j) │ │ #40           (o) │
//   │ Draft the post    │ │ Fix the form      │
//   │ ▮▮▯ (• Writing)   │ │ ⚠ 🗓 Nov 2         │
//   └───────────────────┘ └───────────────────┘
export function IssueBoard({
	issues,
	statuses,
	team,
	today,
	onOpen,
	onNew,
}: {
	issues: Issue[];
	// The statuses the list keeps, a column each; every status when empty.
	statuses: IssueStatus[];
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus) => void;
}) {
	const [moved, setMoved] = useState<Record<string, IssueStatus>>({});
	const [lifted, setLifted] = useState<Issue | null>(null);
	const sensors = useSensors(
		useSensor(BoardPointer, { activationConstraint: { distance: DRAG_DISTANCE } }),
		useSensor(KeyboardSensor),
	);

	// A card dropped on another column: shown there at once, its status saved, the override let go
	// once the reload has it.
	function drop(event: DragEndEvent) {
		setLifted(null);
		const issue = issues.find((each) => each.id === event.active.id);
		const status = ISSUE_STATUSES.find((each) => each === event.over?.id);
		if (issue === undefined || status === undefined) return;
		if ((moved[issue.id] ?? issue.status) === status) return;
		setMoved((before) => ({ ...before, [issue.id]: status }));
		attempt(() => api.updateIssue({ key: issue.id, change: { status } }));
		setTimeout(() => setMoved((before) => without(before, issue.id)), SETTLE_MS);
	}

	function lift(event: DragStartEvent) {
		setLifted(issues.find((each) => each.id === event.active.id) ?? null);
	}

	return (
		<DndContext
			sensors={sensors}
			onDragStart={lift}
			onDragEnd={drop}
			onDragCancel={() => setLifted(null)}
		>
			<div className="flex min-h-full items-start gap-3 overflow-x-auto px-4 py-3">
				{columnsOf(issues, statuses, moved).map((column) => (
					<BoardColumn
						key={column.status}
						column={column}
						team={team}
						today={today}
						onOpen={onOpen}
						onNew={onNew}
					/>
				))}
			</div>
			<DragOverlay>
				<Ghost issue={lifted} team={team} today={today} />
			</DragOverlay>
		</DndContext>
	);
}

// `moved` without the issue `id`'s override.
function without(moved: Record<string, IssueStatus>, id: string): Record<string, IssueStatus> {
	const { [id]: _, ...rest } = moved;
	return rest;
}

// One column: its header, then its cards; a drop target, lit while a card is over it.
function BoardColumn({
	column,
	team,
	today,
	onOpen,
	onNew,
}: {
	column: Column;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus) => void;
}) {
	const droppable = useDroppable({ id: column.status });
	const name = STATUS_NAMES[column.status];
	const lit = droppable.isOver ? "bg-hairline" : "bg-hairline-soft";
	return (
		<section
			ref={droppable.setNodeRef}
			aria-label={name}
			className={`flex w-72 shrink-0 flex-col gap-2 rounded-md p-2 transition-colors ${lit}`}
		>
			<header className="flex h-7 items-center gap-2 ps-1">
				<StatusIcon status={column.status} />
				<h2 className="text-label-sm text-ink">{name}</h2>
				<span className="text-body-sm text-mute tabular-nums">{column.issues.length}</span>
				<span className="ms-auto">
					<IconButton
						label={`New issue in ${name}`}
						size="sm"
						icon={<Plus aria-hidden="true" className="size-4" />}
						onClick={() => onNew(column.status)}
					/>
				</span>
			</header>
			<ul className="flex flex-col gap-2">
				{column.issues.map((issue) => (
					<Card key={issue.id} issue={issue} team={team} today={today} onOpen={onOpen} />
				))}
			</ul>
		</section>
	);
}

// A card, dragged anywhere on it; pressed, it opens the issue. The card left behind while it is
// dragged is faint, its copy (`Ghost`) following the pointer.
function Card({
	issue,
	team,
	today,
	onOpen,
}: {
	issue: Issue;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
}) {
	const draggable = useDraggable({ id: issue.id });
	const faint = draggable.isDragging ? "opacity-40" : "";
	return (
		<li ref={draggable.setNodeRef} {...draggable.listeners} className={faint}>
			<button
				type="button"
				{...draggable.attributes}
				onClick={() => onOpen(issue.id)}
				className="flex w-full cursor-pointer flex-col gap-2 rounded-md border border-hairline bg-canvas-elevated p-3 text-start shadow-whisper transition-colors hover:border-mute focus-visible:outline-2 focus-visible:outline-link"
			>
				<Face issue={issue} team={team} today={today} />
			</button>
		</li>
	);
}

// What a card shows, the same on the board and following the pointer.
function Face({ issue, team, today }: { issue: Issue; team: Team; today: Date }) {
	return (
		<>
			<span className="flex items-center justify-between gap-2">
				<span className="text-body-sm text-mute tabular-nums">#{issue.number}</span>
				<Assignee team={team} assigneeId={issue.assigneeId} />
			</span>
			<span dir="auto" className="line-clamp-2 text-label-sm text-ink">
				{issue.title}
			</span>
			<span className="flex flex-wrap items-center gap-1.5">
				<PriorityIcon priority={issue.priority} />
				{issue.labels.slice(0, 2).map((label) => (
					<LabelPill key={label.id} name={label.name} />
				))}
				<Due dueOn={issue.dueOn} today={today} />
				<Steps done={issue.subIssues.done} total={issue.subIssues.total} />
			</span>
		</>
	);
}

function Assignee({ team, assigneeId }: { team: Team; assigneeId: string | null }) {
	const member = memberOf(team.members, assigneeId);
	if (member === null) return null;
	return <Initial email={member.email} />;
}

// Its due day, red once passed; nothing without one.
function Due({ dueOn, today }: { dueOn: string | null; today: Date }) {
	if (dueOn === null) return null;
	const tone = overdue(dueOn, today) ? "text-error" : "text-body";
	return (
		<span className={`flex items-center gap-1 text-body-sm ${tone}`}>
			<CalendarDays className="size-3.5" aria-hidden="true" />
			{dueName(dueOn, today)}
		</span>
	);
}

// The card following the pointer while one is dragged; nothing otherwise.
function Ghost({ issue, team, today }: { issue: Issue | null; team: Team; today: Date }) {
	if (issue === null) return null;
	return (
		<div className="flex w-68 cursor-grabbing flex-col gap-2 rounded-md border border-hairline bg-canvas-elevated p-3 shadow-whisper">
			<Face issue={issue} team={team} today={today} />
		</div>
	);
}
