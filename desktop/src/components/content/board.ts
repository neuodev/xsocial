import { type IdeaGroupId, IdeaGroupIdSchema, IdeaIdSchema, type UserId } from "@xsocial/common";
import { sortBy } from "remeda";

import type { ContentTag, Idea, IdeaGroup } from "@/api";
import type { Topic } from "@/changes";

/**
 * The Ideas board's arithmetic, apart from its screens (ideas.tsx, column.tsx, idea.tsx), so it is
 * tested on its own.
 */

/**
 * What an idea, as a column or its page loads it, changes with: "ideas" itself; "issues", whose
 * status and assignee its card shows; "content-tags", whose names it shows; "refs", as a ref
 * removed leaves its `refIds`.
 */
export const IDEA_TOPICS: readonly Topic[] = ["ideas", "issues", "content-tags", "refs"];

/**
 * What a card or a column dropped on: a card, at its index in its column as shown, or a column
 * itself (its empty space), which holds `count` cards as shown.
 */
export type Over =
	| {
			/** A card. */
			type: "idea";
			/** The column the card is in. */
			groupId: IdeaGroupId;
			/** The card's place in its column as shown, from 0. */
			index: number;
	  }
	| {
			/** A column's empty space. */
			type: "group";
			/** The column. */
			groupId: IdeaGroupId;
			/** How many cards the column shows. */
			count: number;
	  };

/**
 * Where an idea dropped on `over` goes: into its group, at the place of the card it dropped on
 * (that card and those below move down one), or at the bottom of a column dropped on itself.
 * As the API places it (`move_idea`): taken out of where it was, then put in at the index.
 *
 * | over                                  | lands          |
 * | ------------------------------------- | -------------- |
 * | idea of group b at index 2            | b, index 2     |
 * | group c holding 4 cards               | c, index 4     |
 */
export function landing(over: Over): {
	/** The group it goes into. */
	groupId: IdeaGroupId;
	/** Its place there, from 0. */
	index: number;
} {
	if (over.type === "idea") return { groupId: over.groupId, index: over.index };
	return { groupId: over.groupId, index: over.count };
}

/** An idea on its way to a new place, shown there while the app saves the move. */
export type Moving = {
	/** The idea moving. */
	idea: Idea;
	/** The group it goes into. */
	groupId: string;
	/** Its place there, from 0; past the end, the bottom. */
	index: number;
};

/**
 * A column's ideas as shown: as loaded, with an idea `moving` taken out of wherever it was and,
 * in its new group, put in at its new index (at the bottom, past the end). Taking it out of a
 * column it already left, or putting it where it already is, changes nothing, so it shows right
 * before the app's new order comes back and after.
 *
 * | ideas   | group | moving       | arranged  |
 * | ------- | ----- | ------------ | --------- |
 * | a b c   | g     | none         | a b c     |
 * | a b c   | g     | b to g, 0    | b a c     |
 * | a b c   | g     | b to h, 0    | a c       |
 * | a c     | h     | b to h, 1    | a b c     |
 * | a c     | h     | b to h, 9    | a c b     |
 */
export function arranged(ideas: Idea[], group: string, moving: Moving | null): Idea[] {
	if (moving === null) return ideas;

	/** The column without the idea moving; all it shows when the idea goes to another column. */
	const others = ideas.filter((idea) => idea.id !== moving.idea.id);
	if (moving.groupId !== group) return others;

	/** The idea put in at its index, held at the end: index 9 among a c → 2, so a c b. */
	const index = Math.min(moving.index, others.length);
	return [...others.slice(0, index), moving.idea, ...others.slice(index)];
}

/**
 * The groups as shown: in the order `order` (their ids left to right) while a new order is being
 * saved, else as loaded. A group missing from `order` keeps its place after the ordered ones.
 *
 * | groups | order | ordered |
 * | ------ | ----- | ------- |
 * | a b c  | none  | a b c   |
 * | a b c  | c a b | c a b   |
 * | a b c  | b a   | b a c   |
 */
export function ordered(groups: IdeaGroup[], order: string[] | null): IdeaGroup[] {
	if (order === null) return groups;

	/**
	 * A group's place in `order`, one past its end when it is missing, so those missing keep their
	 * own order after it (the sort is stable): order b a → b 0, a 1, c 2.
	 */
	const rank = (group: IdeaGroup) => {
		const at = order.indexOf(group.id);
		if (at === -1) return order.length;
		return at;
	};
	return sortBy(groups, rank);
}

/**
 * A change to the board's groups, as it shows at once while the app answers (ideas.tsx): a group
 * added on the right, or one removed.
 */
export type GroupChange =
	| {
			/** A group added. */
			kind: "added";
			/** The group, under its stand-in id (`pendingGroup`). */
			group: IdeaGroup;
	  }
	| {
			/** A group removed. */
			kind: "removed";
			/** The group's id. */
			id: string;
	  };

/**
 * The groups as `change` leaves them.
 *
 * | groups | change     | regrouped |
 * | ------ | ---------- | --------- |
 * | a b    | added c    | a b c     |
 * | a b c  | removed b  | a c       |
 */
export function regrouped(groups: IdeaGroup[], change: GroupChange): IdeaGroup[] {
	if (change.kind === "added") return [...groups, change.group];
	return groups.filter((group) => group.id !== change.id);
}

/**
 * A group just added, under a stand-in id ("pending:<at>") until its own comes back with the
 * reload: last on the board, holding no ideas.
 */
export function pendingGroup({
	name,
	at,
}: {
	/** The name typed for it. */
	name: string;
	/** When it was added, in milliseconds since the epoch, which its stand-in id is made of. */
	at: number;
}): IdeaGroup {
	const id = IdeaGroupIdSchema.parse(`pending:${at}`);
	return { id, name, position: Number.MAX_SAFE_INTEGER, ideas: 0, createdAt: at };
}

/**
 * An idea just added on top of `groupId`, by `by`, under a stand-in id ("pending:<at>") until
 * its own comes back with the reload: untagged, linked to nothing.
 */
export function pendingIdea({
	body,
	groupId,
	by,
	at,
}: {
	/** Its markdown, as typed. */
	body: string;
	/** The group it goes on top of. */
	groupId: IdeaGroupId;
	/** The member who added it. */
	by: UserId;
	/** When it was added, in milliseconds since the epoch, which its stand-in id is made of. */
	at: number;
}): Idea {
	return {
		id: IdeaIdSchema.parse(`pending:${at}`),
		groupId,
		position: 0,
		body,
		createdBy: by,
		tags: [],
		refIds: [],
		issues: [],
		createdAt: at,
		updatedAt: at,
	};
}

/**
 * What a card shows of an idea's markdown: its first line as its title, and the lines after it
 * (the card clamps them to a few), each as plain text, markdown's marks taken off (`plain`).
 *
 * | body                                           | title                | rest                    |
 * | ---------------------------------------------- | -------------------- | ----------------------- |
 * | "# Why we hire slowly\n\n- one **bad** hire"   | "Why we hire slowly" | "one bad hire"          |
 * | "Pricing"                                      | "Pricing"            | ""                      |
 */
export function preview(body: string): {
	/** The first line that reads as anything, as plain text. */
	title: string;
	/** The lines after it that read as anything, as plain text, one per line. */
	rest: string;
} {
	/** The lines that read as anything, as plain text. */
	const lines = body
		.split("\n")
		.map(plain)
		.filter((line) => line !== "");
	const title = lines.at(0);

	/** Only marks, or nothing: no line reads as anything. */
	if (title === undefined) return { title: "", rest: "" };
	return { title, rest: lines.slice(1).join("\n") };
}

/**
 * A line of markdown as it reads: without its heading's #, its list's - or 1., its quote's >,
 * its bold, italic, code and strike marks, and a link's address (its words kept); a space
 * written as `&nbsp;` (as the editor once saved a blank line) is a space, and a line of nothing
 * else is blank.
 *
 * | line                          | plain            |
 * | ----------------------------- | ---------------- |
 * | "## Why we hire"              | "Why we hire"    |
 * | "- one **bad** hire"          | "one bad hire"   |
 * | "1. `ship` it"                | "ship it"        |
 * | "> see [the post](https://…)" | "see the post"   |
 */
export function plain(line: string): string {
	return line
		.replace(/&nbsp;| /g, " ")
		.trim()
		.replace(/^#{1,6}\s+/, "")
		.replace(/^([-*+]|\d+\.)\s+(\[[ xX]\]\s+)?/, "")
		.replace(/^>\s?/, "")
		.replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
		.replace(/(\*\*|__|~~|`|\*|_)/g, "")
		.trim();
}

/**
 * A card's name for screen readers, which announce it as it is dragged: its title, as it reads.
 *
 * | body                           | summary              |
 * | ------------------------------ | -------------------- |
 * | "# Why we hire slowly\n- one…" | "Why we hire slowly" |
 * | "  Pricing  "                  | "Pricing"            |
 */
export function summary(body: string): string {
	return preview(body).title;
}

/**
 * The tags whose names hold what was typed, whatever its case; all of them for nothing typed.
 *
 * | tags                | query  | matching         |
 * | ------------------- | ------ | ---------------- |
 * | Hiring, Pricing     | ""     | Hiring, Pricing  |
 * | Hiring, Pricing     | "ri"   | Hiring, Pricing  |
 * | Hiring, Pricing     | "HIR"  | Hiring           |
 */
export function matching(tags: ContentTag[], query: string): ContentTag[] {
	const typed = query.trim().toLowerCase();
	return tags.filter((tag) => tag.name.toLowerCase().includes(typed));
}

/**
 * What was typed, as a new tag's name, when no tag is named so already, whatever its case; null
 * for nothing typed or a name taken.
 *
 * | tags     | query      | creatable |
 * | -------- | ---------- | --------- |
 * | Hiring   | " Pricing" | "Pricing" |
 * | Hiring   | "hiring"   | null      |
 * | Hiring   | "  "       | null      |
 */
export function creatable(tags: ContentTag[], query: string): string | null {
	const name = query.trim();
	if (name === "") return null;

	/** A tag already named so, whatever its case: "hiring" takes Hiring's name. */
	const taken = tags.some((tag) => tag.name.toLowerCase() === name.toLowerCase());
	if (taken) return null;
	return name;
}

/**
 * An idea's tags `ids`, with `id` taken off when it was on, put on at the end when it was not.
 *
 * | ids | id | toggled |
 * | --- | -- | ------- |
 * | a b | b  | a       |
 * | a   | b  | a b     |
 */
export function toggled<Id extends string>(ids: Id[], id: Id): Id[] {
	if (ids.includes(id)) return ids.filter((each) => each !== id);
	return [...ids, id];
}
