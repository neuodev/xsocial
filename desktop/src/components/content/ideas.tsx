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
import { type IdeaGroupId, type IdeaId, IdeaIdSchema } from "@xsocial/common";
import { Button, GrowingText, Menu, Skeleton } from "@xsocial/ui";
import { Plus, Search } from "lucide-react";
import { type ReactNode, startTransition, useOptimistic, useState } from "react";
import { api, type ContentTag, type IdeaGroup, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import {
	type GroupChange,
	landing,
	type Moving,
	ordered,
	pendingGroup,
	regrouped,
} from "@/components/content/board";
import { Column } from "@/components/content/column";
import { Composer, type Opening, openNew } from "@/components/content/drafts/composer";
import { seedOfIdea } from "@/components/content/drafts/draft";
import {
	announcements,
	BoardPointer,
	collide,
	type Dragged,
	dragged,
} from "@/components/content/drag";
import { IdeaGhost } from "@/components/content/idea";
import { IdeaPage } from "@/components/content/page";
import { BarActions } from "@/components/frame";
import { loadedTeam, TeamContext, useOwnTeam } from "@/components/issues/team";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSettled } from "@/hooks/settled";
import { useShowing } from "@/showing";

/**
 * How long a move shows its new place after the app saved it, in milliseconds, covering the
 * refresh it triggers: the board shows the same with or without it (board.ts, `arranged`,
 * `ordered`), so it only spares a flicker back to the old place while the new order loads.
 */
const SETTLE_MS = 1500;

/**
 * How far the pointer moves before a press becomes a drag, in pixels: less is a click, which opens
 * the card. Enough that a click that slips a little on a trackpad still opens it.
 */
const DRAG_DISTANCE = 8;

/**
 * Content's Ideas section (docs/content.md, §4.1): the org's Ideas board, Buffer-style, as
 * Linear's board view: filling the panel from its left edge, its groups as soft grey lanes,
 * left to right, scrolling sideways past the panel's width, and a last, quiet lane to add a
 * group. Cards are dragged anywhere, lanes by their headers; a card's tags are picked, created,
 * renamed and removed from its tag button. At the bar's right: a search, a tag to keep to, and
 * "+ New idea", the screen's one primary action, which opens the first lane's field. Claude
 * works the same board (list_ideas, add_idea, move_idea…), and it reloads as anyone changes it.
 * A card pressed opens the idea on its own page in the board's place (page.tsx), as an issue
 * opens in Work; "Draft a post" on it opens the draft on a page of its own (composer.tsx), going
 * back to the idea; "Ideas" in the bar goes back to the board.
 *
 *   Content › Ideas                                  [🔍 Search] (Any tag ▾) (+ New idea)
 *   ◌ New  1        + │ ◔ Drafting  1     + │ ● Published  0  + │  + New group…
 *   ┌ card ┐          │ ┌ card ┐           │                   │
 *
 * A group added or removed shows so at once, held until the groups load again, which undoes what
 * the app refused (board.ts, `regrouped`).
 */
export function Ideas() {
	const [loaded, reloadGroups] = useCommand(api.ideaGroups);
	const [groups, showChange] = useOptimistic<Loaded<IdeaGroup[]>, GroupChange>(loaded, regroup);

	/** Each change to the groups: shown at once, asked of the app, held until they load again. */
	function changeGroups(change: GroupChange, act: () => Promise<unknown>) {
		startTransition(async () => {
			showChange(change);
			await toastFailure(act());
			await reloadGroups();
		});
	}
	const acts: GroupActs = {
		add: (name) =>
			changeGroups({ kind: "added", group: pendingGroup({ name, at: Date.now() }) }, () =>
				api.addIdeaGroup(name),
			),
		remove: (id) => changeGroups({ kind: "removed", id }, () => api.removeIdeaGroup(id)),
	};
	const [tags] = useCommand(api.contentTags);

	/** The search as typed, and the words asked for once typing pauses. */
	const [typed, setTyped] = useState("");
	const search = useSettled(typed.trim(), SEARCH_MS);
	const [tag, setTag] = useState<string | null>(null);
	/** The lane whose field is open for a new idea, if any. */
	const [adding, setAdding] = useState<string | null>(null);
	/** The idea open on its page, if any. */
	const [opened, setOpened] = useState<IdeaId | null>(null);
	/**
	 * An idea shown from elsewhere (its card in the agent's chat, an issue's ideas) opens on its
	 * page; its id comes on a window event as a plain string, so branded here.
	 */
	useShowing("ideas", (id) => setOpened(IdeaIdSchema.parse(id)));
	/** A post being drafted from an idea, on its page in the board's place. */
	const [drafting, setDrafting] = useState<Opening | null>(null);
	/** The org's members, for who is on each idea's issues (components/content/issues.tsx). */
	const team = loadedTeam(useOwnTeam());
	const known = loadedTags(tags);
	const filter: Kept = { tag, search: wordsOf(search) };

	/** A draft open takes the board's place, then an idea open; else the board. */
	if (drafting !== null)
		return <Composer key={drafting.key} opening={drafting} onBack={() => setDrafting(null)} />;
	if (opened !== null) {
		return (
			<TeamContext.Provider value={team}>
				<IdeaPage
					key={opened}
					id={opened}
					groups={loadedGroups(groups)}
					tags={known}
					onBack={() => setOpened(null)}
					onDraft={(idea) => setDrafting(openNew(seedOfIdea(idea)))}
				/>
			</TeamContext.Provider>
		);
	}
	return (
		<TeamContext.Provider value={team}>
			<BarActions>
				<SearchBox text={typed} onChange={setTyped} />
				<TagFilter tags={known} tag={tag} onTag={setTag} />
				<Button
					variant="primary"
					onClick={() => setAdding(firstOf(groups))}
					className="flex items-center gap-1.5"
				>
					<Plus aria-hidden="true" className="size-4" />
					New idea
				</Button>
			</BarActions>
			<Board
				groups={groups}
				acts={acts}
				tags={known}
				filter={filter}
				adding={adding}
				onAdding={setAdding}
				onOpen={setOpened}
			/>
		</TeamContext.Provider>
	);
}

/** What the board does to its groups, each shown at once. */
type GroupActs = {
	/** Adds a group named `name` on the right. */
	add: (name: string) => void;
	/** Removes a group, by id. */
	remove: (id: IdeaGroupId) => void;
};

/** The groups loaded with `change` shown on them; still loading or failed, as they are. */
function regroup(groups: Loaded<IdeaGroup[]>, change: GroupChange): Loaded<IdeaGroup[]> {
	if (groups.state !== "ready") return groups;
	return { state: "ready", data: regrouped(groups.data, change) };
}

/** The board's groups, for an idea's page to move it between; none until they load. */
function loadedGroups(groups: Loaded<IdeaGroup[]>): IdeaGroup[] {
	if (groups.state !== "ready") return [];
	return groups.data;
}

/** How long typing must pause before the search is asked of the native side, in milliseconds. */
const SEARCH_MS = 300;

/** What the board's lanes keep to; null for any. */
export type Kept = {
	/** The id of the tag every idea shown has. */
	tag: string | null;
	/** The words every idea shown holds. */
	search: string | null;
};

/** The words to search for; null for none. */
function wordsOf(search: string): string | null {
	if (search === "") return null;
	return search;
}

/** The first lane, for "+ New idea"; none while the groups load. */
function firstOf(groups: Loaded<IdeaGroup[]>): string | null {
	if (groups.state !== "ready") return null;
	const first = groups.data.at(0);
	if (first === undefined) return null;
	return first.id;
}

/** Finds ideas as you type, by every word, in every lane. */
function SearchBox({ text, onChange }: { text: string; onChange: (text: string) => void }) {
	return (
		<div className="relative w-52">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label="Search ideas"
				autoComplete="off"
				value={text}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder="Search ideas"
				className="h-8 w-full rounded-sm border border-hairline bg-transparent ps-8 pe-2 text-body-md text-ink placeholder:text-faint focus:border-mute focus:outline-none"
			/>
		</div>
	);
}

/** The tag every lane keeps to: any, or one; nothing while the org has no tags. */
function TagFilter({
	tags,
	tag,
	onTag,
}: {
	/** The org's content tags, to pick from. */
	tags: ContentTag[];
	/** The id of the tag kept to; null for any. */
	tag: string | null;
	/** Keeps to another tag, or to any (null). */
	onTag: (tag: string | null) => void;
}) {
	if (tags.length === 0) return null;
	const options = [
		{ value: "", label: "Any tag" },
		...tags.map((each) => ({ value: each.id, label: each.name })),
	];
	return (
		<Menu
			aria-label="Tag"
			value={chosenTag(tag)}
			options={options}
			onChange={(value) => onTag(tagChosen(value))}
		/>
	);
}

/** The menu's value for the tag kept to: its id, or "" for Any tag. */
function chosenTag(tag: string | null): string {
	if (tag === null) return "";
	return tag;
}

/** The tag kept to, from the menu's value: its id, or null for Any tag (""). */
function tagChosen(value: string): string | null {
	if (value === "") return null;
	return value;
}

/**
 * The board's last column, quiet: "+ New group…", where Enter adds the group on the right, at
 * once, clearing the field (`onAdd`), and Escape clears what was typed.
 */
function AddGroup({ onAdd }: { onAdd: (name: string) => void }) {
	const [name, setName] = useState("");

	/** Adds the group named, unless only spaces were typed, and clears the field. */
	function add() {
		if (name.trim() === "") return;
		onAdd(name);
		setName("");
	}

	return (
		<div className="flex w-75 shrink-0 items-center gap-2 rounded-md px-3 py-2.5 text-mute transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft">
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

/** What every lane of the board is given alike. */
type Lanes = {
	/** What the board does to its groups. */
	acts: GroupActs;
	/** The org's content tags. */
	tags: ContentTag[];
	/** The tag and words the lanes keep to. */
	filter: Kept;
	/** The lane whose field is open for a new idea, if any. */
	adding: string | null;
	/** Opens a lane's field for a new idea, or closes it (null). */
	onAdding: (group: string | null) => void;
	/** Opens an idea on its page. */
	onOpen: (id: IdeaId) => void;
};

/** The board: its lanes once the groups load, their shape while they do. */
function Board({ groups, ...lanes }: Lanes & { groups: Loaded<IdeaGroup[]> }) {
	if (groups.state === "loading") return <Loading />;
	if (groups.state === "failed") return <Unavailable what="the ideas" />;
	return <Columns groups={groups.data} {...lanes} />;
}

/**
 * The tags to pick from on a card: none until they load, or if they failed (their toast says
 * why).
 */
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

/**
 * The board's columns, with their cards, dragged and dropped:
 *
 * - a card dropped on another takes its place (it and those below move down one), dropped on a
 *   column's empty space goes to its bottom; saved with `move_idea`;
 * - a column dropped on another takes its place along the board; saved with
 *   `order_idea_groups`.
 *
 * Each shows in its new place at once (`moving`, `order`), and stays so while the app saves it
 * and refreshes; a save that fails puts it back, its toast saying why.
 */
function Columns({
	groups,
	acts,
	tags,
	filter,
	adding,
	onAdding,
	onOpen,
}: Lanes & { groups: IdeaGroup[] }) {
	const [moving, setMoving] = useState<Moving | null>(null);
	const [order, setOrder] = useState<IdeaGroupId[] | null>(null);
	/** What is being dragged, if anything, and the lane it is over. */
	const [active, setActive] = useState<Dragged | null>(null);
	const [overGroup, setOverGroup] = useState<string | null>(null);
	const sensors = useSensors(
		useSensor(BoardPointer, { activationConstraint: { distance: DRAG_DISTANCE } }),
		/** Space picks a card up and drops it; Enter is left to the card, which opens it. */
		useSensor(KeyboardSensor, {
			coordinateGetter: sortableKeyboardCoordinates,
			keyboardCodes: { start: ["Space"], cancel: ["Escape"], end: ["Space"] },
		}),
	);
	const shown = ordered(groups, order);

	/** Holds what was picked up, for the lanes and the ghost to show. */
	function pickUp(event: DragStartEvent) {
		setActive(dragged(event.active.data.current));
	}

	/** Marks the lane the drag is over. */
	function hover(event: DragOverEvent) {
		setOverGroup(groupUnder(event.over));
	}

	/** Lets go of what was dragged, the drag ending or cancelled. */
	function release() {
		setActive(null);
		setOverGroup(null);
	}

	/** Lets go, then moves the lane or the card dropped where it was dropped. */
	function drop(event: DragEndEvent) {
		release();
		const from = dragged(event.active.data.current);
		const to = dragged(event.over?.data.current);
		if (from === null || to === null) return;
		if (from.type === "group") {
			reorder(from.groupId, to.groupId);
			return;
		}
		move(from, to);
	}

	/**
	 * Shows the card `from` where it landed on `to` at once, and saves it there; unmoved, nothing.
	 */
	async function move(from: Extract<Dragged, { type: "idea" }>, to: Dragged) {
		const lands = landing(to);
		if (lands.groupId === from.groupId && lands.index === from.index) return;
		const next: Moving = { idea: from.idea, groupId: lands.groupId, index: lands.index };
		setMoving(next);
		const saved = await toastFailure(
			api.moveIdea({ id: from.idea.id, groupId: lands.groupId, index: lands.index }),
		);
		endShowing(saved, () => setMoving((current) => newerThan(current, next)));
	}

	/**
	 * Shows the lane `from` in the place of the lane `to` at once, and saves the new order: lanes
	 * a b c, b dropped on a → b a c. Unmoved, or either lane gone, nothing.
	 */
	async function reorder(from: IdeaGroupId, to: IdeaGroupId) {
		const ids = shown.map((group) => group.id);
		const fromIndex = ids.indexOf(from);
		const toIndex = ids.indexOf(to);
		if (fromIndex === -1 || toIndex === -1 || fromIndex === toIndex) return;
		const next = arrayMove(ids, fromIndex, toIndex);
		setOrder(next);
		const saved = await toastFailure(api.orderIdeaGroups(next));
		endShowing(saved, () => setOrder((current) => newerThan(current, next)));
	}

	/** Whether a card, not a lane, is being dragged over the lane `groupId`, to drop there. */
	function cardOver(groupId: string): boolean {
		return overGroup === groupId && active?.type === "idea";
	}

	return (
		<DndContext
			sensors={sensors}
			collisionDetection={collide}
			accessibility={{ announcements }}
			onDragStart={pickUp}
			onDragOver={hover}
			onDragEnd={drop}
			onDragCancel={release}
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
							place={{ at: shown.indexOf(group), of: shown.length }}
							tags={tags}
							filter={filter}
							adding={adding === group.id}
							onAdding={(open) => onAdding(addingOf(group.id, open))}
							moving={moving}
							over={cardOver(group.id)}
							onOpen={onOpen}
							onRemove={() => acts.remove(group.id)}
						/>
					))}
					<AddGroup onAdd={acts.add} />
				</Row>
			</SortableContext>
			<DragOverlay dropAnimation={null}>
				<Ghost active={active} />
			</DragOverlay>
		</DndContext>
	);
}

/** The lane whose field is open once `groupId`'s is opened or closed: it, or none. */
function addingOf(groupId: string, open: boolean): string | null {
	if (!open) return null;
	return groupId;
}

/**
 * The lanes' row, filling the panel from its left edge to its foot, scrolling sideways past its
 * right edge; each lane as tall as the panel at most, its cards scrolling within it.
 */
function Row({ children }: { children: ReactNode }) {
	return <div className="flex h-full items-start gap-3 overflow-x-auto px-6 py-4">{children}</div>;
}

/** The group a drag is over: the column's, or the card's column; none outside the board. */
function groupUnder(over: DragOverEvent["over"]): string | null {
	if (over === null) return null;
	const data = dragged(over.data.current);
	if (data === null) return null;
	return data.groupId;
}

/**
 * What a move shows after its save: nothing more of `mine` (the app's own order now shows), but
 * a newer move, if one was made meanwhile.
 */
function newerThan<T>(current: T | null, mine: T): T | null {
	if (current === mine) return null;
	return current;
}

/**
 * Ends a move's showing: at once when its save failed, so it goes back; a moment after one that
 * worked (`SETTLE_MS`), once the app's refresh has its new place.
 */
function endShowing(saved: boolean, end: () => void) {
	if (!saved) {
		end();
		return;
	}
	setTimeout(end, SETTLE_MS);
}

/** What follows the pointer while dragging: the card's text, or the column's name. */
function Ghost({ active }: { active: Dragged | null }) {
	if (active === null) return null;
	if (active.type === "idea") return <IdeaGhost idea={active.idea} />;
	return (
		<div className="w-75 cursor-grabbing rounded-md bg-hairline-soft px-3 py-2.5 shadow-whisper">
			<p dir="auto" className="truncate text-label-sm text-ink">
				{active.name}
			</p>
		</div>
	);
}

/** Three columns' shape while the board loads. */
function Loading() {
	return (
		<div className="flex gap-3 px-6 py-4">
			<span className="sr-only">Loading the ideas</span>
			<ColumnSkeleton />
			<ColumnSkeleton />
			<ColumnSkeleton />
		</div>
	);
}

/** A lane's shape while the board loads: its name and two cards of different heights. */
function ColumnSkeleton() {
	return (
		<div className="flex w-75 shrink-0 flex-col gap-2 rounded-md bg-hairline-soft p-2">
			<Skeleton className="m-1 h-5 w-24" />
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-24 w-full" />
		</div>
	);
}
