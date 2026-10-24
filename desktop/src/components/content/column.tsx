import { SortableContext, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Button, Editable, GrowingText, IconButton, More, Skeleton } from "@xsocial/ui";
import { Trash2 } from "lucide-react";
import { useState } from "react";

import { api, attempt, type ContentTag, type Idea, type IdeaGroup } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { arranged, type Moving } from "@/components/content/board";
import type { Dragged } from "@/components/content/drag";
import { IdeaCard } from "@/components/content/idea";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// One group of the Ideas board, as a column, Linear-style:
//
// - its header: its name, renamed where it shows (click it and type), and its count, and remove
//   while the pointer is over it; dragged, it moves the column along the board (ideas.tsx);
// - a quiet field to add an idea on top;
// - its ideas, top to bottom, a page at a time, each card opened in its side peek with a click,
//   and dragged anywhere on the board, shown in its new place at once while the app saves it
//   (`moving`).
//
//   New                     🗑 3   ← 🗑 on hover; drag the header to move the column
//   New idea…                      ← click, type, ⌘↵ to add
//   [idea] [idea] [idea]
export function Column({
	group,
	tags,
	moving,
	over,
	onOpen,
}: {
	group: IdeaGroup;
	tags: ContentTag[];
	moving: Moving | null;
	// Whether a card being dragged is over this column.
	over: boolean;
	// Opens an idea in its side peek.
	onOpen: (id: string) => void;
}) {
	const [ideas, more] = usePages(
		(from) => api.ideas({ group: group.id, tag: null, search: null }, from),
		group.id,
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
	return (
		<section
			ref={sortable.setNodeRef}
			style={{
				transform: CSS.Translate.toString(sortable.transform),
				transition: sortable.transition,
			}}
			aria-label={group.name}
			className={`flex w-72 shrink-0 flex-col gap-3 rounded-md p-2 transition-colors ${ground(over, sortable.isDragging)}`}
		>
			<Header group={group} handle={sortable} />
			<AddIdea group={group} />
			<IdeaList ideas={ideas} shown={shown} more={more} tags={tags} onOpen={onOpen} />
		</section>
	);
}

// The column's ideas as shown: as loaded, arranged around a card on its way (board.ts); none
// while they load.
function shownIdeas(ideas: Loaded<Pages<Idea>>, group: string, moving: Moving | null): Idea[] {
	if (ideas.state !== "ready") return [];
	return arranged(ideas.data.items, group, moving);
}

// The column's ground: none, so its cards lift straight off the canvas (DESIGN.md: cards lift a
// step off it, never sink into a well); the soft grey while a card is over it, to drop there;
// faint while it is itself dragged (its copy follows the pointer).
function ground(over: boolean, dragging: boolean): string {
	if (dragging) return "opacity-40";
	if (over) return "bg-hairline-soft";
	return "";
}

// The header is the column's handle: dragged, it moves the column; a key starts a drag only on
// the header itself, never in its name.
function Header({ group, handle }: { group: IdeaGroup; handle: ReturnType<typeof useSortable> }) {
	return (
		<header
			ref={handle.setActivatorNodeRef}
			{...handle.attributes}
			{...handle.listeners}
			className="group/header flex cursor-grab items-center gap-1 rounded-sm focus-visible:outline-2 focus-visible:outline-link"
		>
			<div className="min-w-0 flex-1">
				<Editable
					value={group.name}
					label="The group's name"
					singleLine
					className="text-label-sm text-ink"
					save={(name) => attempt(() => api.renameIdeaGroup({ id: group.id, name }))}
				/>
			</div>
			<div className="opacity-0 transition-opacity group-focus-within/header:opacity-100 group-hover/header:opacity-100">
				<IconButton
					label={`Remove ${group.name}`}
					hint="Its ideas go to the bottom of the first group left. The board keeps at least one group."
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={() => attempt(() => api.removeIdeaGroup(group.id))}
				/>
			</div>
			<span className="text-label-sm text-mute">{group.ideas}</span>
		</header>
	);
}

// A quiet field for a new idea, on top of the group: ⌘↵ (or Add, once something is written) adds
// it, Escape clears it; emptied once added.
function AddIdea({ group }: { group: IdeaGroup }) {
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
		<div className="flex flex-col gap-2">
			<GrowingText
				value={body}
				onChange={setBody}
				label={`A new idea in ${group.name}`}
				placeholder="New idea…"
				onSubmit={add}
				onCancel={() => setBody("")}
			/>
			<AddButton adding={adding} body={body} onAdd={add} />
		</div>
	);
}

// Add, shown once something is written, with the key that does the same.
function AddButton({ adding, body, onAdd }: { adding: boolean; body: string; onAdd: () => void }) {
	if (body.trim() === "") return null;
	return (
		<div className="flex items-center gap-2">
			<Button variant="primary" busy={adding} onClick={onAdd}>
				Add
			</Button>
			<span className="text-body-sm text-mute">or ⌘↵</span>
		</div>
	);
}

// The column's cards, sortable among themselves, and a skeleton asking for the next page as it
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

// The cards; nothing for an empty column, which is its name and its "New idea…" line alone.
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
		<div className="flex flex-col gap-2 rounded-sm border border-hairline bg-canvas-elevated p-3">
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-2/3" />
		</div>
	);
}
