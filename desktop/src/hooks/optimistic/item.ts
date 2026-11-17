import { createContext, useContext, useOptimistic } from "react";

import { toastFailure } from "@/api";
import type { Loaded } from "@/hooks/command";
import type { Pages } from "@/hooks/pages";

/**
 * An action on one item of a list (AGENTS.md, React: every action is optimistic): awaits the
 * command (a refusal a toast, `toastFailure`), then the list's reload, so what the action showed
 * holds until the truth replaces it. Called inside a `startTransition`, whose optimistic changes it
 * holds.
 *
 *   startTransition(() => item.leave(api.snoozeActivity(id)));
 */
export type Hold = (command: Promise<unknown>) => Promise<void>;

/**
 * What an action can do to the item it is on, as the list it is listed on provides it.
 *
 *   const item = useItem();
 *   startTransition(() => item.leave(api.snoozeActivity(id)));
 */
export type Item = {
	/**
	 * The item leaves the list at once (settled, snoozed, archived, retried off Failed), held out
	 * of it until the list loads again, which puts it back if the app refused.
	 */
	leave: Hold;
	/**
	 * The item stays, the action's own change on it (a line cancelled, a button gone) held until
	 * the list loads again.
	 */
	hold: Hold;
};

/**
 * Outside any list (the agent's chats): each action only awaits its command, its change held
 * until the app answers; the "changed" the app then says loads the screen again.
 */
const ALONE: Item = {
	leave: async (command) => {
		await toastFailure(command);
	},
	hold: async (command) => {
		await toastFailure(command);
	},
};

/** The item an action is on, provided around each item by its list (`useLeaving`'s `itemOf`). */
export const ItemContext = createContext<Item>(ALONE);

/** The item the component is on, as its list provides it; `ALONE` outside any list. */
export function useItem(): Item {
	return useContext(ItemContext);
}

/**
 * A paged list whose items can leave it at once: the pages as shown, those that left hidden until
 * the list loads again, and the `Item` each of its items provides its actions.
 *
 *   const [cards, more, reload] = usePages(load, key, { id: idOf, topics: ["activities"] });
 *   const [shown, itemOf] = useLeaving(cards, idOf, reload);
 *   <ItemContext value={itemOf(card.activity.id)}>…</ItemContext>
 *
 * | items   | leave(b) | while the app answers | after the reload, b gone | after a refusal |
 * | ------- | -------- | --------------------- | ------------------------ | --------------- |
 * | a b c   | asked    | a c                   | a c                      | a b c           |
 */
export function useLeaving<T>(
	pages: Loaded<Pages<T>>,
	id: (item: T) => string,
	reload: () => Promise<void>,
): [Loaded<Pages<T>>, (itemId: string) => Item] {
	const [gone, hide] = useOptimistic<ReadonlySet<string>, string>(
		new Set(),
		(now, itemId) => new Set([...now, itemId]),
	);

	/** The item's actions: both await the command and hold until the reload; `leave` hides it first. */
	function itemOf(itemId: string): Item {
		const hold: Hold = async (command) => {
			await toastFailure(command);
			await reload();
		};
		const leave: Hold = async (command) => {
			hide(itemId);
			await hold(command);
		};
		return { leave, hold };
	}

	return [without(pages, gone, id), itemOf];
}

/**
 * A list's items that stay in it: every one, but those that left; the rest as it was.
 *
 *   items [a b c], gone {b} → items [a c]
 */
export function without<T>(
	pages: Loaded<Pages<T>>,
	gone: ReadonlySet<string>,
	id: (item: T) => string,
): Loaded<Pages<T>> {
	if (pages.state !== "ready" || gone.size === 0) return pages;
	const items = pages.data.items.filter((item) => !gone.has(id(item)));
	return { state: "ready", data: { ...pages.data, items } };
}

/**
 * A part of `item` whose actions leave the item where it is: the lines scheduled under an activity
 * in To review, whose cancelling takes the line off, not the activity.
 */
export function partOf(item: Item): Item {
	return { leave: item.hold, hold: item.hold };
}

/**
 * An item that stays where it is whatever is done to it (a Feed card's suggestion): each action
 * held until every one of `reloads` (the suggestion's, the feed's) has loaded again, `leave` the
 * same as `hold`.
 */
export function stayingOf(...reloads: (() => Promise<void>)[]): Item {
	const hold: Hold = async (command) => {
		await toastFailure(command);
		await Promise.all(reloads.map((reload) => reload()));
	};
	return { leave: hold, hold };
}
