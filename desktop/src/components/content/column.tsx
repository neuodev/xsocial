import { SortableContext, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Editable, GrowingText, IconButton, More, Skeleton } from "@xsocial/ui";
import { Plus, Trash2 } from "lucide-react";
import { useState } from "react";

import { api, attempt, type ContentTag, type Idea, type IdeaGroup } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { arranged, type Moving } from "@/components/content/board";
import type { Dragged } from "@/components/content/drag";
import { IdeaCard } from "@/components/content/idea";
import type { Kept } from "@/components/content/ideas";
import { Ring } from "@/components/content/ring";
import type { Loaded } from "@/hooks/command";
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
// - its ideas, top to bottom, a page at a time, each card opened in its side peek with a click,
//   and dragged anywhere on the board, shown in its new place at once while the app saves it
//   (`moving`); kept to the board's tag and words (`filter`).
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
	// Opens an idea in its side peek.
	onOpen: (id: string) => void;
}) {
	const [ideas, more] = usePages(
		(from) => api.ideas({ group: group.id, ...filter }, from),
		`${group.id}:${filter.tag}:${filter.search}`,
		(idea) => idea.id,
	);
	const shown = shownIdeas(ideas, group.id, moving);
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
				count={narrowed ? shown.length : group.ideas}
				handle={sortable}
				onAdd={() => onAdding(true)}
			/>
			<div className="flex min-h-0 flex-col gap-2 overflow-y-auto px-2 pb-2">
				<AddIdea group={group} open={adding} onOpen={onAdding} />
				<IdeaList ideas={ideas} shown={shown} more={more} tags={tags} onOpen={onOpen} />
			</div>
		</section>
	);
}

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
}: {
	group: IdeaGroup;
	place: { at: number; of: number };
	count: number;
	handle: ReturnType<typeof useSortable>;
	onAdd: () => void;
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
				save={(name) => attempt(() => api.renameIdeaGroup({ id: group.id, name }))}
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
					onClick={() => attempt(() => api.removeIdeaGroup(group.id))}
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
}: {
	group: IdeaGroup;
	open: boolean;
	onOpen: (open: boolean) => void;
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
	return <IdeaField group={group} onClose={() => onOpen(false)} />;
}

function IdeaField({ group, onClose }: { group: IdeaGroup; onClose: () => void }) {
	const [body, setBody] = useState("");
	const [adding, setAdding] = useState(false);

	async function add() {
		if (body.trim() === "" || adding) return;
		setAdding(true);
		const added = await attempt(() => api.addIdea({ body, groupId: group.id, tagIds: [] }));
		setAdding(false);
		if (added) setBody("");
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
	onOpen,
}: {
	ideas: Loaded<Pages<Idea>>;
	shown: Idea[];
	more: (from: string) => void;
	tags: ContentTag[];
	onOpen: (id: string) => void;
}) {
	if (ideas.state === "loading") return <Loading />;
	if (ideas.state === "failed") return <Unavailable what="its ideas" />;
	return (
		<SortableContext items={shown.map((idea) => idea.id)} strategy={verticalListSortingStrategy}>
			<Cards shown={shown} tags={tags} onOpen={onOpen} />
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
	onOpen,
}: {
	shown: Idea[];
	tags: ContentTag[];
	onOpen: (id: string) => void;
}) {
	if (shown.length === 0) return null;
	return (
		<ul className="flex flex-col gap-2">
			{shown.map((idea, index) => (
				<IdeaCard key={idea.id} idea={idea} index={index} tags={tags} onOpen={onOpen} />
			))}
		</ul>
	);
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
