import {
	DndContext,
	type DragEndEvent,
	type DragOverEvent,
	DragOverlay,
	type DragStartEvent,
	KeyboardSensor,
	useSensor,
	useSensors,
} from "@dnd-kit/core";
import {
	arrayMove,
	horizontalListSortingStrategy,
	SortableContext,
	sortableKeyboardCoordinates,
} from "@dnd-kit/sortable";
import { GrowingText, Skeleton } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { type ReactNode, useState } from "react";

import { api, attempt, type ContentTag, type IdeaGroup } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { landing, type Moving, ordered } from "@/components/content/board";
import { Column } from "@/components/content/column";
import {
	announcements,
	BoardPointer,
	collide,
	type Dragged,
	dragged,
} from "@/components/content/drag";
import { IdeaGhost } from "@/components/content/idea";
import { IdeaPeek } from "@/components/content/peek";
import { type Loaded, useCommand } from "@/hooks/command";

// How long a move shows its new place after the app saved it, covering the refresh it triggers:
// the board shows the same with or without it (board.ts, `arranged`, `ordered`), so it only
// spares a flicker back to the old place while the new order loads.
const SETTLE_MS = 1500;

// How far the pointer moves before a press becomes a drag: less is a click, which opens the
// card. Enough that a click that slips a little on a trackpad still opens it.
const DRAG_DISTANCE = 8;

// Content's Ideas section (docs/content.md, §4.1): the org's Ideas board, Buffer-style, worked
// Linear-style: its groups as columns, left to right, scrolling sideways past the page's width,
// and a last, quiet column to add a group. Cards are dragged anywhere, columns by their headers;
// a card's tags are picked, created, renamed and removed from its tag button. Claude works the
// same board (list_ideas, add_idea, move_idea…), and it reloads as anyone changes it.
//
//   ┌ New ─────┐ ┌ Drafting ┐ ┌ Ready ───┐  + New group…
//   │ …        │ │ …        │ │ …        │
export function Ideas() {
	const [groups] = useCommand(api.ideaGroups);
	const [tags] = useCommand(api.contentTags);
	return <Board groups={groups} tags={tags} />;
}

// The board's last column, quiet: "+ New group…", where Enter adds the group on the right and
// Escape clears what was typed.
function AddGroup() {
	const [name, setName] = useState("");

	async function add() {
		if (name.trim() === "") return;
		if (await attempt(() => api.addIdeaGroup(name))) setName("");
	}

	return (
		<div className="flex w-72 shrink-0 items-center gap-2 rounded-md p-2 text-mute transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft">
			<Plus aria-hidden="true" className="size-4 shrink-0" />
			<GrowingText
				value={name}
				onChange={setName}
				label="A new group"
				placeholder="New group…"
				singleLine
				onSubmit={add}
				onCancel={() => setName("")}
				className="text-label-sm text-ink"
			/>
		</div>
	);
}

function Board({ groups, tags }: { groups: Loaded<IdeaGroup[]>; tags: Loaded<ContentTag[]> }) {
	if (groups.state === "loading") return <Loading />;
	if (groups.state === "failed") return <Unavailable what="the ideas" />;
	return <Columns groups={groups.data} tags={loadedTags(tags)} />;
}

// The tags to pick from on a card: none until they load, or if they failed (their toast says
// why).
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

// The board's columns, with their cards, dragged and dropped:
//
// - a card dropped on another takes its place (it and those below move down one), dropped on a
//   column's empty space goes to its bottom; saved with `move_idea`;
// - a column dropped on another takes its place along the board; saved with
//   `order_idea_groups`.
//
// Each shows in its new place at once (`moving`, `order`), and stays so while the app saves it
// and refreshes; a save that fails puts it back, its toast saying why.
function Columns({ groups, tags }: { groups: IdeaGroup[]; tags: ContentTag[] }) {
	const [moving, setMoving] = useState<Moving | null>(null);
	const [order, setOrder] = useState<string[] | null>(null);
	const [active, setActive] = useState<Dragged | null>(null);
	const [overGroup, setOverGroup] = useState<string | null>(null);
	// The idea open in its side peek, if any.
	const [opened, setOpened] = useState<string | null>(null);
	const sensors = useSensors(
		useSensor(BoardPointer, { activationConstraint: { distance: DRAG_DISTANCE } }),
		// Space picks a card up and drops it; Enter is left to the card, which opens it.
		useSensor(KeyboardSensor, {
			coordinateGetter: sortableKeyboardCoordinates,
			keyboardCodes: { start: ["Space"], cancel: ["Escape"], end: ["Space"] },
		}),
	);
	const shown = ordered(groups, order);

	function start(event: DragStartEvent) {
		setActive(dragged(event.active.data.current));
	}

	function over(event: DragOverEvent) {
		setOverGroup(groupUnder(event.over));
	}

	function end(event: DragEndEvent) {
		setActive(null);
		setOverGroup(null);
		const from = dragged(event.active.data.current);
		const to = dragged(event.over?.data.current);
		if (from === null || to === null) return;
		if (from.type === "group") {
			reorder(from.groupId, to.groupId);
			return;
		}
		move(from, to);
	}

	async function move(from: Extract<Dragged, { type: "idea" }>, to: Dragged) {
		const { groupId, index } = landing(to);
		if (groupId === from.groupId && index === from.index) return;
		const next: Moving = { idea: from.idea, groupId, index };
		setMoving(next);
		const saved = await attempt(() => api.moveIdea({ id: from.idea.id, groupId, index }));
		settle(saved, () => setMoving((current) => keepOther(current, next)));
	}

	async function reorder(from: string, to: string) {
		const ids = shown.map((group) => group.id);
		const fromIndex = ids.indexOf(from);
		const toIndex = ids.indexOf(to);
		if (fromIndex === -1 || toIndex === -1 || fromIndex === toIndex) return;
		const next = arrayMove(ids, fromIndex, toIndex);
		setOrder(next);
		const saved = await attempt(() => api.orderIdeaGroups(next));
		settle(saved, () => setOrder((current) => keepOther(current, next)));
	}

	return (
		<DndContext
			sensors={sensors}
			collisionDetection={collide}
			accessibility={{ announcements }}
			onDragStart={start}
			onDragOver={over}
			onDragEnd={end}
			onDragCancel={() => {
				setActive(null);
				setOverGroup(null);
			}}
		>
			<SortableContext
				items={shown.map((group) => group.id)}
				strategy={horizontalListSortingStrategy}
			>
				<Row>
					{shown.map((group) => (
						<Column
							key={group.id}
							group={group}
							tags={tags}
							moving={moving}
							over={overGroup === group.id && active?.type === "idea"}
							onOpen={setOpened}
						/>
					))}
					<AddGroup />
				</Row>
			</SortableContext>
			<DragOverlay dropAnimation={null}>
				<Ghost active={active} />
			</DragOverlay>
			<Opened id={opened} groups={shown} tags={tags} onClose={() => setOpened(null)} />
		</DndContext>
	);
}

// The columns' row: it starts in line with the page's title (the columns' own 8px padding taken
// back), and runs to the screen panel's right edge, past the page's reading width, scrolling
// sideways from there. (100cqw - 100%) / 2 is the room between the page's content and that edge:
// 100cqw is the panel's scroller's width (an `@container`, frame.tsx), 100% the page's content's.
function Row({ children }: { children: ReactNode }) {
	return (
		<div className="-ms-2 -me-[calc((100cqw-100%)/2)] flex items-start gap-2 overflow-x-auto pe-6 pb-2">
			{children}
		</div>
	);
}

// The idea open in its side peek; nothing while none is. Keyed by it, so another opens afresh.
function Opened({
	id,
	groups,
	tags,
	onClose,
}: {
	id: string | null;
	groups: IdeaGroup[];
	tags: ContentTag[];
	onClose: () => void;
}) {
	if (id === null) return null;
	return <IdeaPeek key={id} id={id} groups={groups} tags={tags} onClose={onClose} />;
}

// The group a drag is over: the column's, or the card's column; none outside the board.
function groupUnder(over: DragOverEvent["over"]): string | null {
	if (over === null) return null;
	const data = dragged(over.data.current);
	if (data === null) return null;
	return data.groupId;
}

// What a move shows after its save: nothing more of `mine` (the app's own order now shows), but
// a newer move, if one was made meanwhile.
function keepOther<T>(current: T | null, mine: T): T | null {
	if (current === mine) return null;
	return current;
}

// Ends a move's showing: at once when its save failed, so it goes back; a moment after one that
// worked (`SETTLE_MS`), once the app's refresh has its new place.
function settle(saved: boolean, end: () => void) {
	if (!saved) {
		end();
		return;
	}
	setTimeout(end, SETTLE_MS);
}

// What follows the pointer while dragging: the card's text, or the column's name.
function Ghost({ active }: { active: Dragged | null }) {
	if (active === null) return null;
	if (active.type === "idea") return <IdeaGhost idea={active.idea} />;
	return (
		<div className="w-72 cursor-grabbing rounded-md border border-hairline bg-canvas-elevated p-3 shadow-whisper">
			<p dir="auto" className="truncate text-label-sm text-ink">
				{active.name}
			</p>
		</div>
	);
}

// Three columns' shape while the board loads.
function Loading() {
	return (
		<div className="flex gap-3">
			<span className="sr-only">Loading the ideas</span>
			<ColumnSkeleton />
			<ColumnSkeleton />
			<ColumnSkeleton />
		</div>
	);
}

function ColumnSkeleton() {
	return (
		<div className="flex w-72 shrink-0 flex-col gap-3 p-2">
			<Skeleton className="h-5 w-24" />
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-24 w-full" />
		</div>
	);
}
