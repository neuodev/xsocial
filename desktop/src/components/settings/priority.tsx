import { IconButton, Pill, Skeleton } from "@xsocial/ui";
import { ArrowDown, ArrowUp, X } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, type Tag, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";

// The tags ranked by how much the user cares about the posts that carry them. Runs check first
// the leads whose recent posts carry the highest-ranked tag, after how active a lead is, whose
// turn it is and its posts' importance (src-tauri/src/priority.rs). The ranked tags are listed in
// order, each movable up and down or taken out; the others below, each added at the bottom with
// a click. The ranking is one block of the group, the tags not ranked another. Every change is
// optimistic (AGENTS.md, React): the new ranking shows at once, is saved whole, and holds until
// the tags load again; a refusal toasts, and the reload puts back what is true.
//
//   Priority tags
//   Runs check first the leads whose recent posts carry the tag at the top, …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ 1  Funding                                          ↑ ↓ ✕    │
//   │ 2  Hiring                                           ↑ ↓ ✕    │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Not ranked                                                    │
//   │ (Event) (Job post)                                            │
//   └──────────────────────────────────────────────────────────────┘
export function Priority() {
	const [tags, reload] = useCommand(api.tags, "", { topics: ["tags"] });
	const [shown, show] = useOptimistic(tags, rankedAs);

	// Shows the ranking `ids` at once, saves it (a refusal a toast), then holds it until the tags
	// have loaded again.
	function rank(ids: string[]) {
		startTransition(async () => {
			show(ids);
			await toastFailure(api.setPriorityTags(ids));
			await reload();
		});
	}

	return (
		<Group
			title="Priority tags"
			help="Runs check first the leads whose recent posts carry the tag at the top, then the next. It sorts leads equally active, equally due and with equally important posts, so it decides who is checked when the budget runs short."
		>
			<Body tags={shown} rank={rank} />
		</Group>
	);
}

// Saves a new ranking, the highest first, by the tags' ids.
type Rank = (ids: string[]) => void;

function Body({ tags, rank }: { tags: Loaded<Tag[]>; rank: Rank }) {
	if (tags.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-16 w-full" label="Loading the tags" />
			</Block>
		);
	}
	if (tags.state === "failed") {
		return (
			<Block>
				<Unavailable what="the tags" />
			</Block>
		);
	}
	if (tags.data.length === 0) {
		return (
			<Block>
				<p className="text-body-sm text-mute">Add a tag above to rank it here.</p>
			</Block>
		);
	}
	const order = ranked(tags.data).map((tag) => tag.id);
	return (
		<>
			<Ranked tags={ranked(tags.data)} order={order} rank={rank} />
			<Unranked tags={unranked(tags.data)} order={order} rank={rank} />
		</>
	);
}

// The ranked tags, the highest first; a line saying so when none is ranked.
function Ranked({ tags, order, rank }: { tags: Tag[]; order: string[]; rank: Rank }) {
	if (tags.length === 0) {
		return (
			<Block>
				<p className="text-body-sm text-mute">
					No tag ranked yet: runs order leads without them. Rank one below.
				</p>
			</Block>
		);
	}
	return (
		<Block>
			<ol className="flex flex-col gap-2">
				{tags.map((tag, place) => (
					<RankedTag key={tag.id} tag={tag} place={place} order={order} rank={rank} />
				))}
			</ol>
		</Block>
	);
}

//   1  Funding                 ↑ ↓ ✕
function RankedTag({
	tag,
	place,
	order,
	rank,
}: {
	tag: Tag;
	place: number;
	order: string[];
	rank: Rank;
}) {
	return (
		<li className="flex items-center gap-3">
			<span className="w-5 text-end text-label-sm text-mute tabular-nums">{place + 1}</span>
			<span dir="auto" className="min-w-0 flex-1 truncate text-label-sm text-ink">
				{tag.name}
			</span>
			<IconButton
				label={`Move ${tag.name} up`}
				icon={<ArrowUp aria-hidden="true" className="size-4" />}
				disabled={place === 0}
				onClick={() => rank(moved(order, place, -1))}
			/>
			<IconButton
				label={`Move ${tag.name} down`}
				icon={<ArrowDown aria-hidden="true" className="size-4" />}
				disabled={place === order.length - 1}
				onClick={() => rank(moved(order, place, 1))}
			/>
			<IconButton
				label={`Stop ranking ${tag.name}`}
				icon={<X aria-hidden="true" className="size-4" />}
				onClick={() => rank(order.filter((id) => id !== tag.id))}
			/>
		</li>
	);
}

// The tags not ranked, each a pill that ranks it at the bottom; nothing when all are ranked.
function Unranked({ tags, order, rank }: { tags: Tag[]; order: string[]; rank: Rank }) {
	if (tags.length === 0) return null;
	return (
		<Block label="Not ranked" help="Press one to rank it at the bottom.">
			<div className="flex flex-wrap items-center gap-2">
				{tags.map((tag) => (
					<Pill
						key={tag.id}
						label={tag.name}
						active={false}
						onClick={() => rank([...order, tag.id])}
					/>
				))}
			</div>
		</Block>
	);
}

// The tags as they show once ranked `ids`, the highest first, before the app answers: each tag
// in `ids` gets its place as its priority, every other none. Applied again to each fresh answer
// while the ranking is saved, it gives the same tags: idempotent. Nothing changes while they load.
//
// | tags (priority)          | ids        | after                     |
// | ------------------------ | ---------- | ------------------------- |
// | a 0, b 1, c null         | [b, a]     | a 1, b 0, c null          |
// | a 0, b 1, c null         | [a, b, c]  | a 0, b 1, c 2             |
// | a 0, b 1, c null         | [b]        | a null, b 0, c null       |
export function rankedAs(tags: Loaded<Tag[]>, ids: string[]): Loaded<Tag[]> {
	if (tags.state !== "ready") return tags;
	const data = tags.data.map((tag) => ({ ...tag, priority: placeOf(ids, tag.id) }));
	return { state: "ready", data };
}

// A tag's place in a ranking, 0 the highest; null when it is not in it.
function placeOf(ids: readonly string[], id: string): number | null {
	const place = ids.indexOf(id);
	if (place === -1) return null;
	return place;
}

// The ranked tags, the highest first: priority 0 first. `sort` sorts in place, but only the
// array `flatMap` just made, never the tags passed in.
export function ranked(tags: readonly Tag[]): Tag[] {
	return tags
		.flatMap((tag) => (tag.priority === null ? [] : [{ tag, priority: tag.priority }]))
		.sort((a, b) => a.priority - b.priority)
		.map(({ tag }) => tag);
}

// The tags not ranked, in the order they were added.
export function unranked(tags: readonly Tag[]): Tag[] {
	return tags.filter((tag) => tag.priority === null);
}

// The ranking with the tag at `place` moved `by` places, up (-1) or down (1), swapping with the
// one it passes; unchanged when that would go past either end.
//
// | ids        | place | by | moved      |
// | ---------- | ----- | -- | ---------- |
// | [a, b, c]  | 1     | -1 | [b, a, c]  |
// | [a, b, c]  | 1     | 1  | [a, c, b]  |
// | [a, b, c]  | 0     | -1 | [a, b, c]  |
// | [a, b, c]  | 2     | 1  | [a, b, c]  |
export function moved(ids: readonly string[], place: number, by: -1 | 1): string[] {
	const target = place + by;
	const here = ids.at(place);
	const there = ids.at(target);
	if (target < 0 || here === undefined || there === undefined) return [...ids];
	return ids.map((id, index) => {
		if (index === place) return there;
		if (index === target) return here;
		return id;
	});
}
