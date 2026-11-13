import {
	type ActivityCard,
	type ActivityId,
	type Engage,
	type Importance,
	safe,
	type ToReview,
} from "@xsocial/common";
import { type Loaded, type Pages, toast, usePages } from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import { onEngaged } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";
import { DESTINATIONS, moved } from "@/panel/review/moves";

/**
 * Whether To review can ask the app at all, checked when it opens and on "Try again":
 *
 * | state      | meaning                                      | panel shows             |
 * | ---------- | -------------------------------------------- | ----------------------- |
 * | `loading`  | asking the app                               | skeletons of the cards  |
 * | `open`     | the app answers, at this extension's version | the tabs and the cards  |
 * | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
 * | `outdated` | this extension is not the app's version      | how to update it        |
 */
export type Gate = { state: "loading" } | { state: "open" } | Blocked;

/**
 * How often the list and its counts are read again while open, in milliseconds: 30 × 1,000 = 30 s.
 * The app writes proposals after each run (8am and 1pm), and the user may act from the desktop
 * window or Claude, none of which the panel hears of.
 */
export const REFRESH_EVERY = 30 * 1000;

/**
 * Asks the app whether the panel can use it, when mounted and again on `retry`, from the
 * skeleton.
 */
export function useGate(): { gate: Gate; retry: () => void } {
	const [gate, setGate] = useState<Gate>({ state: "loading" });

	/** Shows the skeleton, asks the app, then shows what it said. */
	const check = useCallback(async () => {
		setGate({ state: "loading" });
		const stop = await blocked();
		if (stop) return setGate(stop);
		setGate({ state: "open" });
	}, []);

	useEffect(() => {
		check();
	}, [check]);
	return { gate, retry: check };
}

/**
 * Calls `changed` every REFRESH_EVERY and as soon as the service worker records something the user
 * made by hand (record.ts), until the returned function stops it.
 */
function onChanged(changed: () => void): () => void {
	const timer = setInterval(changed, REFRESH_EVERY);
	const stop = onEngaged(changed);
	return () => {
		clearInterval(timer);
		stop();
	};
}

/**
 * To review's shelves after its levels: what the user snoozed until tomorrow, and what they
 * archived until they unarchive or delete it.
 */
export type Shelf = "snoozed" | "archived";

/** The To review sub-tab open: one level of importance (null for All), or a shelf (null for none). */
export type Tab = { importance: Importance | null; shelf: Shelf | null };

/**
 * What a card's button does to its activity, taking the card off the list at once (`useReview`,
 * `act`).
 */
export type Act = (card: ActivityCard) => void;

/** What a card's buttons do to its activity, each by name. */
export type Acts = {
	/** Settles it, taking it off the list. */
	settle: Act;
	/** Snoozes it until tomorrow. */
	snooze: Act;
	/** Wakes it, back in To review now. */
	wake: Act;
	/** Archives it. */
	archive: Act;
	/** Unarchives it, back in To review now. */
	unarchive: Act;
	/** Deletes it for good. */
	remove: Act;
};

/**
 * To review's activities of the `tab` open, a page at a time as the list scrolls, paged by cursor
 * in the app as in the desktop window (@xsocial/ui's `usePages`), and its tabs' counts; both read
 * again on each change (onChanged), without the skeleton in between, and once a card's button did
 * something (`acts`).
 */
export function useReview(tab: Tab) {
	const [cards, more, reload] = usePages({
		load: async (from) => {
			const page = await pageOf(tab, from);
			return { items: page.activities, next: page.next, total: null };
		},
		key: keyOf(tab),
		id: (card: ActivityCard) => card.activity.id,
		onChange: onChanged,
		report: toast,
	});
	const [counts, recount, adjust] = useCounts();

	/** The cards acted on whose list the app has not read back yet, hidden meanwhile. */
	const [gone, setGone] = useState<ReadonlySet<ActivityId>>(new Set());

	/**
	 * Does `name`'s `action` to a card's activity without making the user wait on the app (a few
	 * round trips to the API, seconds on a slow line): the card leaves the list and the tabs'
	 * counts move at once (moves.ts); then the app is asked, and the list and counts are read
	 * again. Refused or out of reach, the card comes back with that read, and a toast says why.
	 */
	const act = useCallback(
		(name: keyof Acts, action: (activityId: ActivityId) => Promise<ActivityCard>): Act =>
			async (card) => {
				const id = card.activity.id;
				const to = DESTINATIONS[name];
				setGone((ids) => new Set(ids).add(id));
				adjust((now) => moved(now, { importance: card.activity.importance, from: tab.shelf, to }));
				const answer = await safe(() => action(id));
				if (answer.errored()) toast(answer.error().message);
				recount();
				await reload();
				setGone((ids) => without(ids, id));
			},
		[reload, recount, adjust, tab.shelf],
	);
	const acts: Acts = {
		settle: act("settle", (id) => desktop().settleActivity(id)),
		snooze: act("snooze", (id) => desktop().snoozeActivity(id)),
		wake: act("wake", (id) => desktop().wakeActivity(id)),
		archive: act("archive", (id) => desktop().archiveActivity(id)),
		unarchive: act("unarchive", (id) => desktop().unarchiveActivity(id)),
		remove: act("remove", (id) => desktop().deleteActivity(id)),
	};

	/**
	 * Schedules what the user composed for an activity (or sends it, `now`), then reads the list
	 * again, its card showing the schedules, and answers once it has: what the composer showed
	 * queued at once holds until then (compose.tsx).
	 */
	const schedule: Schedule = useCallback(
		async (request) => {
			const answer = await safe(() => desktop().scheduleEngagement(request));
			await reload();
			if (answer.errored()) return answer.error().message;
			return null;
		},
		[reload],
	);

	return { cards: shownOf(cards, gone), more, counts, acts, schedule };
}

/** The list as shown: without the cards acted on that the app has not answered for yet. */
function shownOf(
	cards: Loaded<Pages<ActivityCard>>,
	gone: ReadonlySet<ActivityId>,
): Loaded<Pages<ActivityCard>> {
	if (cards.state !== "ready" || gone.size === 0) return cards;
	const items = cards.data.items.filter((card) => !gone.has(card.activity.id));
	return { state: "ready", data: { ...cards.data, items } };
}

/**
 * `ids` without `id`.
 *
 *   {a, b} without a → {b}
 */
function without(ids: ReadonlySet<ActivityId>, id: ActivityId): ReadonlySet<ActivityId> {
	const left = new Set(ids);
	left.delete(id);
	return left;
}

/**
 * Schedules the engagement composed for an activity, in the queue or at once (`now`); resolves
 * with why it could not (scheduling off, nothing to send), or null once it did, the list read
 * again.
 */
export type Schedule = (request: {
	activityId: ActivityId;
	engage: Engage;
	now: boolean;
}) => Promise<string | null>;

/** A page of the tab open: the snoozed or archived activities, or those waiting at its level. */
function pageOf(tab: Tab, from: string | null) {
	if (tab.shelf === "snoozed") return desktop().snoozed(from);
	if (tab.shelf === "archived") return desktop().archived(from);
	return desktop().review(tab.importance, from);
}

/**
 * The name the list goes by, so another tab loads afresh: "snoozed", "archived", "high", or
 * "all".
 */
function keyOf(tab: Tab): string {
	if (tab.shelf !== null) return tab.shelf;
	if (tab.importance === null) return "all";
	return tab.importance;
}

/**
 * How many activities wait for review, for the "To review" tab in the panel's header: null until
 * known, and while the app can't be asked or does not work with this extension (the view itself
 * says why, so the header stays quiet), or when none waits, so the tab reads "To review" alone.
 * Read when the panel opens and again on each change (onChanged).
 *
 *   3 waiting → 3;  none waiting → null;  app closed → null
 */
export function useWaiting(): number | null {
	const [waiting, setWaiting] = useState<number | null>(null);

	/** Asks the app how many wait, quiet (null) while it can't be asked. */
	const read = useCallback(async () => {
		const stop = await blocked();
		if (stop) return setWaiting(null);
		const counts = await safe(() => desktop().countToReview());
		if (counts.errored()) return setWaiting(null);
		setWaiting(waitingOf(counts.unwrap()));
	}, []);

	useEffect(() => {
		read();
		return onChanged(read);
	}, [read]);
	return waiting;
}

/**
 * The count the header shows: how many wait, none at all as null.
 *
 *   total 3 → 3;  total 0 → null
 */
function waitingOf(counts: ToReview): number | null {
	if (counts.total === 0) return null;
	return counts.total;
}

/**
 * How many activities wait for review, in all and at each level: null until the app first answers,
 * and kept as they were when a later read fails (its toast says why). `adjust` moves them at once,
 * as a card's act will (moves.ts), until the app's next count says.
 */
function useCounts(): [ToReview | null, () => void, (change: (now: ToReview) => ToReview) => void] {
	const [counts, setCounts] = useState<ToReview | null>(null);

	/** Asks the app for the counts; a failure toasts and keeps them as they were. */
	const recount = useCallback(async () => {
		const answer = await safe(() => desktop().countToReview());
		if (answer.errored()) return toast(answer.error().message);
		setCounts(answer.unwrap());
	}, []);

	/** Moves the counts at once, as a card's act will. */
	const adjust = useCallback((change: (now: ToReview) => ToReview) => {
		setCounts((now) => adjusted(now, change));
	}, []);

	useEffect(() => {
		recount();
		return onChanged(recount);
	}, [recount]);
	return [counts, recount, adjust];
}

/** The counts changed by `change`; none while none are known. */
function adjusted(now: ToReview | null, change: (now: ToReview) => ToReview): ToReview | null {
	if (now === null) return null;
	return change(now);
}
