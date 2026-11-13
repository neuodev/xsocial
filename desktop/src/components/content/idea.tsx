import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { IdeaId } from "@xsocial/common";
import { IconButton } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { Trash2 } from "lucide-react";
import { startTransition } from "react";

import { api, type ContentTag, type Idea } from "@/api";
import { Viewers } from "@/components/common/viewers";
import { preview } from "@/components/content/board";
import type { Dragged } from "@/components/content/drag";
import { IssueBadges } from "@/components/content/issues";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { date, shortDate } from "@/format";
import { useItem } from "@/hooks/optimistic/item";

/**
 * An idea on the board, as a card, Notion- and Linear-style:
 *
 * - it shows a preview of the idea: its first line as its title, a few lines after it, as plain
 *   text; a click anywhere on it (or Enter) opens the idea on its page to write it
 *   (ideas.tsx): its open button's click area (`after:`) stretches over the whole card, under
 *   its tag and remove buttons, which keep their own;
 * - the card is dragged anywhere: up or down its column, or into another (ideas.tsx), by the
 *   pointer from anywhere on it, or by the keyboard (Space on it, the arrows, Space to drop);
 * - under its text, one footer row, Linear's: the issues carrying it out (status, number, who
 *   has it) and its tags, as pills of one shape, wrapping, and when it was last edited at the
 *   row's end; the row shows only the date while it has neither;
 * - its tag button (a popover to pick, create, rename and remove tags: tags.tsx) and remove float
 *   over its top-right corner while the pointer is over it, or the keyboard is in it, so the card
 *   is only as tall as what it shows.
 *
 *   ┌──────────────────────(🏷 🗑)┐   ← on hover, over the corner
 *   │ Why we hire slowly           │   ← its title
 *   │ one bad hire costs a year    │   ← two lines after it, in grey
 *   │ (◔ #42) j (Hiring) (O) Oct 20 │   ← its issues and tags; who else has it open (O);
 *   └──────────────────────────────┘       when it was last edited
 */
export function IdeaCard({
	idea,
	index,
	tags,
	onOpen,
}: {
	/** The idea it shows. */
	idea: Idea;
	/** Its place in its column, as shown, from 0. */
	index: number;
	/** The org's content tags, to pick from. */
	tags: ContentTag[];
	/** Opens an idea on its page. */
	onOpen: (id: IdeaId) => void;
}) {
	/** What dragging the card carries, for the board to move it (ideas.tsx). */
	const carried: Dragged = { type: "idea", groupId: idea.groupId, index, idea };
	const sortable = useSortable({ id: idea.id, data: carried });
	const shown = preview(idea.body);
	return (
		<li
			ref={sortable.setNodeRef}
			style={{
				transform: CSS.Translate.toString(sortable.transform),
				transition: sortable.transition,
			}}
			{...sortable.listeners}
			className={card({ dragging: sortable.isDragging })}
		>
			<button
				type="button"
				ref={sortable.setActivatorNodeRef}
				{...sortable.attributes}
				onClick={() => onOpen(idea.id)}
				className="flex cursor-pointer flex-col gap-1 rounded-sm text-start after:absolute after:inset-0 after:rounded-md focus-visible:outline-2 focus-visible:outline-link"
			>
				<span dir="auto" className="text-label-sm text-ink">
					{shown.title}
				</span>
				<Rest rest={shown.rest} />
			</button>
			<div className="flex items-center gap-2">
				<div className="flex min-w-0 flex-wrap items-center gap-1.5">
					<IssueBadges issues={idea.issues} />
					<Tags tags={idea.tags} />
				</div>
				<span className="ms-auto flex shrink-0 items-center gap-2">
					<Viewers item={{ kind: "idea", id: idea.id }} size="xs" surface="card" />
					<time
						dateTime={new Date(idea.updatedAt).toISOString()}
						title={`Last edited ${date(idea.updatedAt)}`}
						className="text-body-sm text-faint tabular-nums"
					>
						{shortDate(idea.updatedAt)}
					</time>
				</span>
			</div>
			<Actions idea={idea} tags={tags} />
		</li>
	);
}

/** The lines after the title, in grey, clamped to two; nothing for an idea of one line. */
function Rest({ rest }: { rest: string }) {
	if (rest === "") return null;
	return (
		<span dir="auto" className="line-clamp-2 whitespace-pre-line text-body-sm text-mute">
			{rest}
		</span>
	);
}

/**
 * The card, and as it is left in its place while it is dragged: faint, as its copy follows the
 * pointer.
 */
const card = cva(
	"group relative flex cursor-grab flex-col gap-2.5 rounded-md border border-hairline bg-canvas-elevated p-3 shadow-whisper transition-colors hover:border-mute",
	{ variants: { dragging: { true: "opacity-40", false: "" } } },
);

/** Its tags, each a pill, laid out by the footer's row. */
function Tags({ tags }: { tags: ContentTag[] }) {
	return tags.map((tag) => <TagLabel key={tag.id} tag={tag} />);
}

/**
 * The card's buttons, floating over its top-right corner, so they take no room of their own:
 * shown while the pointer is over the card or the keyboard is in it, and while its tags'
 * popover is open (it holds the focus); hidden, they can't be pressed. Removing it is optimistic
 * (hooks/optimistic/item.ts): the card leaves its lane at once, held out until the lane loads
 * again.
 */
function Actions({ idea, tags }: { idea: Idea; tags: ContentTag[] }) {
	const item = useItem();
	return (
		<div className="pointer-events-none absolute end-1.5 top-1.5 z-10 flex items-center rounded-full border border-hairline bg-canvas-elevated p-px opacity-0 shadow-whisper transition-opacity group-focus-within:pointer-events-auto group-focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100 has-data-popup-open:pointer-events-auto has-data-popup-open:opacity-100">
			<TagMenu
				has={idea.tags}
				tags={tags}
				onTag={(tagIds) => api.updateIdea({ id: idea.id, change: { tagIds } })}
				size="sm"
			/>
			<IconButton
				label="Remove this idea"
				size="sm"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => startTransition(() => item.leave(api.removeIdea(idea.id)))}
			/>
		</div>
	);
}

/** What follows the pointer while a card is dragged: the card's text, on a card of its own. */
export function IdeaGhost({ idea }: { idea: Idea }) {
	const shown = preview(idea.body);
	return (
		<div className="flex w-68 cursor-grabbing flex-col gap-1 rounded-md border border-hairline bg-canvas-elevated p-3 shadow-whisper">
			<span dir="auto" className="text-label-sm text-ink">
				{shown.title}
			</span>
			<Rest rest={shown.rest} />
		</div>
	);
}
