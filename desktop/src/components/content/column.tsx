import { SortableContext, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Editable, GrowingText, IconButton, More, Skeleton } from "@xsocial/ui";
import { Plus, Trash2 } from "lucide-react";
import { startTransition, useOptimistic, useState } from "react";

import { api, type ContentTag, type Idea, type IdeaGroup, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { arranged, type Moving, pendingIdea } from "@/components/content/board";
import type { Dragged } from "@/components/content/drag";
import { IdeaCard } from "@/components/content/idea";
import type { Kept } from "@/components/content/ideas";
import { Ring } from "@/components/content/ring";
import { useTeamContext } from "@/components/issues/team";
import type { Loaded } from "@/hooks/command";
import { type Item, ItemContext, useLeaving } from "@/hooks/optimistic/item";
import { type Pages, usePages } from "@/hooks/pages";

// One group of the Ideas board, as a lane of Linear's board view: a soft grey ground, a step
// darker than the panel, holding its cards, as tall as the panel at most, its cards scrolling
// within it.
//
// - its header: the lane's ring (how far along the board it stands, ring.tsx), its name, renamed
//   where it shows (click it and type), its count right after it (the name as wide as its text),
//   and at the end, on hover, "+" (a new idea on top) and remove; dragged, it moves the lane
//   along the board (ideas.tsx);
// - "+ New idea", quiet, on top, where a new idea goes: a field once pressed (or "+", or the
//   bar's "+ New idea" for the first lane), Enter adding it, Escape closing it;
// - its ideas, top to bottom, a page at a time, each card opened on its page with a click,
//   and dragged anywhere on the board, shown in its new place at once while the app saves it
//   (`moving`); kept to the board's tag and words (`filter`). A new idea shows on top at once,
//   and a lane removed leaves the board at once (ideas.tsx), each held until it loads again.
//
//   ◔ Drafting  3          + 🗑   ← + and 🗑 on hover; drag the header to move the lane
//   + New idea
//   [idea] [idea] [idea]
export function Column({
	group,
	place,
	tags,
	filter,
	adding,
	onAdding,
	moving,
	over,
	onOpen,
	onRemove,
}: {
	group: IdeaGroup;
	// Where the lane stands along the board: its place, from 0, of how many.
	place: { at: number; of: number };
	tags: ContentTag[];
	filter: Kept;
	// Whether its field for a new idea is open.
	adding: boolean;
	onAdding: (open: boolean) => void;
	moving: Moving | null;
	// Whether a card being dragged is over this lane.
	over: boolean;
	// Opens an idea on its page.
	onOpen: (id: string) => void;
	// Removes the lane, off the board at once (ideas.tsx).
	onRemove: () => void;
}) {
	const [loaded, more, reload] = usePages(
		(from) => api.ideas({ group: group.id, ...filter }, from),
		`${group.id}:${filter.tag}:${filter.search}`,
		idOf,
	);
	// An idea removed leaves the lane at once (hooks/optimistic/item.ts, the card's Remove).
	const [ideas, itemOf] = useLeaving(loaded, idOf, reload);
	// The ideas just added, on top of the lane until it loads again with them.
	const [added, show] = useOptimistic<Idea[], Idea>([], (now, idea) => [idea, ...now]);
	const team = useTeamContext();
	const me = team === null ? null : team.me;
	const shown = [...added, ...shownIdeas(ideas, group.id, moving)];

	// Shows a new idea on top at once (by whom, once known), adds it, then holds it until the
	// lane loads again; whether the app took it. Called inside a `startTransition`.
	const add: Adding = async (body) => {
		if (me !== null) show(pendingIdea({ body, groupId: group.id, by: me, at: Date.now() }));
		const took = await toastFailure(api.addIdea({ body, groupId: group.id, tagIds: [] }));
		await reload();
		return took;
	};
	const carried: Dragged = {
		type: "group",
		groupId: group.id,
		name: group.name,
		count: shown.length,
	};
	const sortable = useSortable({ id: group.id, data: carried });
	const narrowed = filter.tag !== null || filter.search !== null;
	return (
		<section
			ref={sortable.setNodeRef}
			style={{
				transform: CSS.Translate.toString(sortable.transform),
				transition: sortable.transition,
			}}
			aria-label={group.name}
			className={`flex max-h-full w-75 shrink-0 flex-col rounded-md transition-colors ${ground(over, sortable.isDragging)}`}
		>
			<Header
				group={group}
				place={place}
				count={narrowed ? shown.length : group.ideas + added.length}
				handle={sortable}
				onAdd={() => onAdding(true)}
				onRemove={onRemove}
			/>
			<div className="flex min-h-0 flex-col gap-2 overflow-y-auto px-2 pb-2">
				<AddIdea group={group} open={adding} onOpen={onAdding} onAdd={add} />
				<IdeaList
					ideas={ideas}
					shown={shown}
					more={more}
					tags={tags}
					itemOf={itemOf}
					onOpen={onOpen}
				/>
			</div>
		</section>
	);
}

// Adds an idea of the text `body` to the lane, shown at once; whether the app took it.
type Adding = (body: string) => Promise<boolean>;

// The lane's ideas as shown: as loaded, arranged around a card on its way (board.ts); none
// while they load.
function shownIdeas(ideas: Loaded<Pages<Idea>>, group: string, moving: Moving | null): Idea[] {
	if (ideas.state !== "ready") return [];
	return arranged(ideas.data.items, group, moving);
}

// The lane's ground: the soft grey, its cards lifting off it; a step darker while a card is over
// it, to drop there; faint while it is itself dragged (its copy follows the pointer).
function ground(over: boolean, dragging: boolean): string {
	if (dragging) return "bg-hairline-soft opacity-40";
	if (over) return "bg-hairline";
	return "bg-hairline-soft";
}

// The header is the lane's handle: dragged, it moves the lane; a key starts a drag only on the
// header itself, never in its name.
function Header({
	group,
	place,
	count,
	handle,
	onAdd,
	onRemove,
}: {
	group: IdeaGroup;
	place: { at: number; of: number };
	count: number;
	handle: ReturnType<typeof useSortable>;
	onAdd: () => void;
	onRemove: () => void;
}) {
	return (
		<header
			ref={handle.setActivatorNodeRef}
			{...handle.attributes}
			{...handle.listeners}
			className="group/header flex h-10 shrink-0 cursor-grab items-center gap-2 rounded-t-md px-3 focus-visible:outline-2 focus-visible:outline-link"
		>
			<Ring at={place.at} of={place.of} />
			<Editable
				value={group.name}
				label="The group's name"
				singleLine
				fit
				className="text-label-sm text-ink"
				save={(name) => toastFailure(api.renameIdeaGroup({ id: group.id, name }))}
			/>
			<span className="shrink-0 text-label-sm text-faint tabular-nums">{count}</span>
			<div className="ms-auto flex items-center opacity-0 transition-opacity group-focus-within/header:opacity-100 group-hover/header:opacity-100">
				<IconButton
					label={`A new idea in ${group.name}`}
					size="sm"
					icon={<Plus aria-hidden="true" className="size-4" />}
					onClick={onAdd}
				/>
				<IconButton
					label={`Remove ${group.name}`}
					hint="Its ideas go to the bottom of the first group left. The board keeps at least one group."
					size="sm"
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={onRemove}
				/>
			</div>
		</header>
	);
}

// "+ New idea", quiet, on top of the lane, where a new idea goes; once open, a field taking the
// caret: Enter adds what was written (staying open for the next), Escape, or leaving it empty,
// closes it.
function AddIdea({
	group,
	open,
	onOpen,
	onAdd,
}: {
	group: IdeaGroup;
	open: boolean;
	onOpen: (open: boolean) => void;
	onAdd: Adding;
}) {
	if (!open) {
		return (
			<button
				type="button"
				onClick={() => onOpen(true)}
				className="flex h-8 cursor-pointer items-center gap-2 rounded-sm px-1 text-body-md text-mute transition-colors hover:text-ink"
			>
				<Plus aria-hidden="true" className="size-4" />
				New idea
			</button>
		);
	}
	return <IdeaField group={group} onAdd={onAdd} onClose={() => onOpen(false)} />;
}

// The field of a new idea. Optimistic: Enter shows the idea on top of the lane and clears the
// field at once, held until the lane loads again (`onAdd`); a refusal toasts, and puts back what
// was written to try again.
function IdeaField({
	group,
	onAdd,
	onClose,
}: {
	group: IdeaGroup;
	onAdd: Adding;
	onClose: () => void;
}) {
	const [body, setBody] = useState("");

	function add() {
		if (body.trim() === "") return;
		const written = body;
		setBody("");
		startTransition(async () => {
			if (!(await onAdd(written))) setBody(written);
		});
	}

	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-3 shadow-whisper">
			<GrowingText
				value={body}
				onChange={setBody}
				label={`A new idea in ${group.name}`}
				placeholder="What's the idea? Enter adds it"
				singleLine
				focusOnMount
				onSubmit={add}
				onCancel={onClose}
				onBlur={() => {
					if (body.trim() === "") onClose();
				}}
				className="text-label-sm text-ink"
			/>
		</div>
	);
}

// The lane's cards, sortable among themselves, and a skeleton asking for the next page as it
// scrolls near.
function IdeaList({
	ideas,
	shown,
	more,
	tags,
	itemOf,
	onOpen,
}: {
	ideas: Loaded<Pages<Idea>>;
	shown: Idea[];
	more: (from: string) => void;
	tags: ContentTag[];
	itemOf: (id: string) => Item;
	onOpen: (id: string) => void;
}) {
	if (ideas.state === "loading") return <Loading />;
	if (ideas.state === "failed") return <Unavailable what="its ideas" />;
	return (
		<SortableContext items={shown.map(idOf)} strategy={verticalListSortingStrategy}>
			<Cards shown={shown} tags={tags} itemOf={itemOf} onOpen={onOpen} />
			<More next={ideas.data.next} onMore={more}>
				<IdeaSkeleton />
			</More>
		</SortableContext>
	);
}

// The cards; nothing for an empty lane, which is its header and "+ New idea" alone.
function Cards({
	shown,
	tags,
	itemOf,
	onOpen,
}: {
	shown: Idea[];
	tags: ContentTag[];
	itemOf: (id: string) => Item;
	onOpen: (id: string) => void;
}) {
	if (shown.length === 0) return null;
	return (
		<ul className="flex flex-col gap-2">
			{shown.map((idea, index) => (
				<Card
					key={idea.id}
					idea={idea}
					index={index}
					tags={tags}
					item={itemOf(idea.id)}
					onOpen={onOpen}
				/>
			))}
		</ul>
	);
}

// One card, its actions acting on it in the lane (`item`, hooks/optimistic/item.ts).
function Card({
	idea,
	index,
	tags,
	item,
	onOpen,
}: {
	idea: Idea;
	index: number;
	tags: ContentTag[];
	item: Item;
	onOpen: (id: string) => void;
}) {
	return (
		<ItemContext value={item}>
			<IdeaCard idea={idea} index={index} tags={tags} onOpen={onOpen} />
		</ItemContext>
	);
}

// An idea's id in the lane.
function idOf(idea: Idea): string {
	return idea.id;
}

// Two ideas' shape while they load.
function Loading() {
	return (
		<div className="flex flex-col gap-2">
			<span className="sr-only">Loading the ideas</span>
			<IdeaSkeleton />
			<IdeaSkeleton />
		</div>
	);
}

function IdeaSkeleton() {
	return (
		<div className="flex flex-col gap-2 rounded-md border border-hairline bg-canvas-elevated p-3">
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-2/3" />
		</div>
	);
}
