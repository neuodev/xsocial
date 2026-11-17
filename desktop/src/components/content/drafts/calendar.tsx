import {
	DndContext,
	type DragEndEvent,
	DragOverlay,
	type DragStartEvent,
	PointerSensor,
	useDraggable,
	useDroppable,
	useSensor,
	useSensors,
} from "@dnd-kit/core";
import { Chip, dayOf, IconButton, Skeleton } from "@xsocial/ui";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";
import { z } from "zod";

import { api, type Listed, type Span, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import {
	movedTo,
	onDay,
	rowsOf,
	spanOf,
	stepped,
	titleOf,
	VIEWS,
	type View,
} from "@/components/content/drafts/days";
import { linesOf } from "@/components/content/drafts/draft";
import { clock, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";
import { toast } from "@/toasts";

// How far the pointer moves before a press on a post becomes a drag: less is a click, which
// opens it.
const DRAG_DISTANCE = 6;

// How many posts a month's day shows before "+2 more"; a week's shows all.
const MONTH_SHOWN = 3;

// How soon a post may be moved to, at the least: a minute ahead, as it is scheduled.
const SOONEST_MS = 60_000;

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const VIEW_NAMES: Record<View, string> = { week: "Week", month: "Month" };

// The view kept across launches: a week or a month.
const ViewSchema = z.enum(["week", "month"]);

// Scheduled as a calendar, Linear-style: a week (Monday to Sunday) or a month of days under a
// header with the way back and on, today, and the view; each post a chip on the day it goes
// out (its time, its first line), soonest first. A chip opens the post's page; dragged to
// another day, the post goes out then, at the same time of day: never on a day passed.
//
//   ‹ Today ›   Oct 26 – Nov 1, 2026                                   (Week) Month
//   Mon 26     Tue 27         Wed 28   Thu 29   Fri 30   Sat 31   Sun 1
//              [9:00 AM Hiring…]
//              [1:00 PM Three…]
//
// It reads only the days it shows (`publicationsWithin`), again as anyone changes them.
export function Calendar({ onOpen }: { onOpen: (id: string) => void }) {
	const [view, setView] = useRemembered<View>("scheduled-calendar", ViewSchema, "week");
	const [anchor, setAnchor] = useState(() => dayOf(Date.now()));
	const span = spanOf(view, anchor);
	const [posts] = useCommand(() => postsWithin(span), `${view}:${anchor}`, {
		topics: ["publications", "content-tags", "ideas"],
	});
	// A post moved and being saved, shown on its new day meanwhile.
	const [moving, setMoving] = useState<{ id: string; at: number } | null>(null);

	async function move(id: string, day: string) {
		// Its time on the day dropped on; nothing for the day it is on, or one passed.
		const post = postsOf(posts).find((each) => each.id === id);
		if (post === undefined || post.scheduledAt === null) return;
		const at = movedTo(post.scheduledAt, day);
		if (at === null || dayOf(post.scheduledAt) === day) return;
		if (at < Date.now() + SOONEST_MS) {
			toast("That time has passed: pick a day ahead.");
			return;
		}
		// Shown there at once; refused, it goes back, its toast saying why.
		setMoving({ id, at });
		const moved = await toastFailure(api.schedulePublication({ id, at }));
		if (!moved) setMoving(null);
	}

	return (
		<div className="flex min-h-full flex-col">
			<header className="flex items-center gap-2 border-hairline border-b px-6 py-2.5">
				<IconButton
					label={`The ${VIEW_NAMES[view].toLowerCase()} before`}
					icon={<ChevronLeft aria-hidden="true" className="size-4" />}
					onClick={() => setAnchor(stepped(view, anchor, -1))}
				/>
				<Chip label="Today" active={false} onClick={() => setAnchor(dayOf(Date.now()))} />
				<IconButton
					label={`The ${VIEW_NAMES[view].toLowerCase()} after`}
					icon={<ChevronRight aria-hidden="true" className="size-4" />}
					onClick={() => setAnchor(stepped(view, anchor, 1))}
				/>
				<h2 className="ms-2 text-label-sm text-ink">{titleOf(view, anchor)}</h2>
				<nav aria-label="Calendar view" className="ms-auto flex items-center gap-1">
					{VIEWS.map((each) => (
						<Chip
							key={each}
							label={VIEW_NAMES[each]}
							active={each === view}
							onClick={() => setView(each)}
						/>
					))}
				</nav>
			</header>
			<Grid
				view={view}
				anchor={anchor}
				posts={posts}
				moving={moving}
				onOpen={onOpen}
				onMove={move}
			/>
		</div>
	);
}

// The posts of the days shown; none for days no span can be made of.
function postsWithin(span: Span | null): Promise<Listed[]> {
	if (span === null) return Promise.resolve([]);
	return api.publicationsWithin("scheduled", span);
}

// The posts loaded; none while they load or if they failed.
function postsOf(posts: Loaded<Listed[]>): Listed[] {
	if (posts.state !== "ready") return [];
	return posts.data;
}

// The posts as shown: as loaded, with one being moved on its new day.
function shownOf(posts: Listed[], moving: { id: string; at: number } | null): Listed[] {
	if (moving === null) return posts;
	return posts.map((post) => (post.id === moving.id ? { ...post, scheduledAt: moving.at } : post));
}

// The days, a row a week under their weekdays' names; each post draggable to another day.
function Grid({
	view,
	anchor,
	posts,
	moving,
	onOpen,
	onMove,
}: {
	view: View;
	anchor: string;
	posts: Loaded<Listed[]>;
	moving: { id: string; at: number } | null;
	onOpen: (id: string) => void;
	onMove: (id: string, day: string) => void;
}) {
	const sensors = useSensors(
		useSensor(PointerSensor, { activationConstraint: { distance: DRAG_DISTANCE } }),
	);
	const [dragged, setDragged] = useState<Listed | null>(null);
	if (posts.state === "failed") return <Unavailable what="what is scheduled" />;
	const shown = shownOf(postsOf(posts), moving);
	const today = dayOf(Date.now());

	function start(event: DragStartEvent) {
		const found = shown.find((post) => post.id === String(event.active.id));
		setDragged(found === undefined ? null : found);
	}

	function end(event: DragEndEvent) {
		setDragged(null);
		if (event.over === null) return;
		onMove(String(event.active.id), String(event.over.id));
	}

	return (
		<DndContext
			sensors={sensors}
			onDragStart={start}
			onDragEnd={end}
			onDragCancel={() => setDragged(null)}
		>
			<div className="grid grid-cols-7 border-hairline border-b">
				{WEEKDAYS.map((name) => (
					<span key={name} className="px-3 py-2 text-body-sm text-mute">
						{name}
					</span>
				))}
			</div>
			<div className="flex flex-1 flex-col">
				{rowsOf(view, anchor).map((week) => (
					<div
						key={week.join()}
						className="grid flex-1 grid-cols-7 divide-x divide-hairline border-hairline border-b"
					>
						{week.map((day, at) => (
							<DayCell
								key={cellKey(day, `${anchor}:${at}`)}
								day={day}
								today={today}
								view={view}
								posts={shown}
								loading={posts.state === "loading"}
								onOpen={onOpen}
							/>
						))}
					</div>
				))}
			</div>
			<DragOverlay dropAnimation={null}>
				<Ghost post={dragged} />
			</DragOverlay>
		</DndContext>
	);
}

// A cell's key: its day; for an empty one (another month's day), its place in the grid.
function cellKey(day: string | null, place: string): string {
	if (day === null) return place;
	return day;
}

// A day's cell's look: today's number ringed; a day passed, greyed and taking no drop; the
// one a post is dragged over, lit.
function cellLook({ over, passed }: { over: boolean; passed: boolean }): string {
	const base = "flex min-h-28 min-w-0 flex-col gap-1 p-1.5 transition-colors";
	if (passed) return `${base} bg-hairline-soft/50`;
	if (over) return `${base} bg-link/10`;
	return base;
}

// One day: its number, then its posts (of those shown), soonest first; a month's day shows
// three and how many more; an empty cell for a day of another month.
function DayCell({
	day,
	today,
	view,
	posts,
	loading,
	onOpen,
}: {
	day: string | null;
	today: string;
	view: View;
	posts: Listed[];
	loading: boolean;
	onOpen: (id: string) => void;
}) {
	const passed = day !== null && day < today;
	const { setNodeRef, isOver } = useDroppable({
		id: cellKey(day, "none"),
		disabled: day === null || passed,
	});
	if (day === null) return <div className="bg-hairline-soft/50" />;
	const its = onDay(posts, day);
	const shown = view === "month" ? its.slice(0, MONTH_SHOWN) : its;
	return (
		<div ref={setNodeRef} className={cellLook({ over: isOver, passed })}>
			<DayNumber day={day} today={day === today} />
			<CellLoading loading={loading} />
			{shown.map((post) => (
				<PostChip key={post.id} post={post} onOpen={() => onOpen(post.id)} />
			))}
			<MoreOn count={its.length - shown.length} />
		</div>
	);
}

// The day's number, today's ringed in ink.
function DayNumber({ day, today }: { day: string; today: boolean }) {
	const number = Number(day.slice(8));
	if (today) {
		return (
			<span className="flex size-6 items-center justify-center rounded-full bg-primary text-body-sm text-on-primary tabular-nums">
				{number}
			</span>
		);
	}
	return (
		<span className="flex size-6 items-center justify-center text-body-sm text-mute tabular-nums">
			{number}
		</span>
	);
}

// A chip's shape while the days' posts load.
function CellLoading({ loading }: { loading: boolean }) {
	if (!loading) return null;
	return <Skeleton className="h-6 w-full" />;
}

// "+2 more", for a month's day with more posts than it shows.
function MoreOn({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="px-1.5 text-body-sm text-mute">+{count} more</span>;
}

// One post on its day, Linear's calendar chip: its time, then its first line; pressed, it
// opens; dragged, it moves to another day. Faint while it is dragged.
//
//   [9:00 AM Hiring is a team sport.]
function PostChip({ post, onOpen }: { post: Listed; onOpen: () => void }) {
	const { attributes, listeners, setNodeRef, isDragging } = useDraggable({ id: post.id });
	return (
		<button
			ref={setNodeRef}
			type="button"
			{...attributes}
			{...listeners}
			onClick={onOpen}
			title={`${titleLine(post)} · goes out ${whenOf(post)}`}
			className={chipLook(isDragging)}
		>
			<span className="shrink-0 text-mute tabular-nums">{timeOf(post)}</span>
			<span dir="auto" className="min-w-0 truncate text-ink">
				{titleLine(post)}
			</span>
		</button>
	);
}

// A chip's look: faint in its place while it is dragged, its copy following the pointer.
function chipLook(dragging: boolean): string {
	const base =
		"flex h-6 w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-sm border border-hairline bg-canvas-elevated px-1.5 text-start text-body-sm shadow-whisper hover:border-mute";
	if (dragging) return `${base} opacity-40`;
	return base;
}

// What follows the pointer while a post is dragged: its chip, on its own.
function Ghost({ post }: { post: Listed | null }) {
	if (post === null) return null;
	return (
		<div className="flex h-6 w-48 cursor-grabbing items-center gap-1.5 rounded-sm border border-mute bg-canvas-elevated px-1.5 text-body-sm shadow-whisper">
			<span className="shrink-0 text-mute tabular-nums">{timeOf(post)}</span>
			<span dir="auto" className="min-w-0 truncate text-ink">
				{titleLine(post)}
			</span>
		</div>
	);
}

// A post's first line; "Empty draft" for none.
function titleLine(post: Listed): string {
	const { title } = linesOf(post.content);
	if (title === "") return "Empty draft";
	return title;
}

// The time a post goes out: "9:00 AM"; nothing for none.
function timeOf(post: Listed): string {
	if (post.scheduledAt === null) return "";
	return clock(post.scheduledAt);
}

// When a post goes out, in full: "Oct 27, 2026, 9:00 AM".
function whenOf(post: Listed): string {
	if (post.scheduledAt === null) return "at no time yet";
	return date(post.scheduledAt);
}
