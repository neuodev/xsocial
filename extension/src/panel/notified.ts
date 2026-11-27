import { type ActivityCard, safe } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { onEngaged } from "@/messages";
import { listAnsweredComments, readNotifications } from "@/notifications";
import { type Blocked, blocked, desktop } from "@/panel/connection";
import { snapshot } from "@/snapshot";

/**
 * What the panel shows beside LinkedIn's notifications page: the leads' activities the user's
 * comments are on, for the notifications the page lists that answer those comments.
 *
 * | state      | meaning                                                  | panel shows             |
 * | ---------- | -------------------------------------------------------- | ----------------------- |
 * | `loading`  | reading the page, asking the app, the first time         | skeletons of the cards  |
 * | `ready`    | `answers` notifications answer the user's comments; `cards` the activities of those the app has | one card each |
 * | `failed`   | the app could not be reached, or it refused              | the reason, "Try again" |
 * | `outdated` | this extension is not the app's version                  | how to update it        |
 */
export type Shown =
	| { state: "loading" }
	| { state: "ready"; answers: number; cards: ActivityCard[] }
	| Blocked;

/**
 * How often the page is read again, in milliseconds: LinkedIn adds notifications as the user
 * scrolls, and the bell's new ones, without loading a page.
 */
const REREAD_MS = 2000;

/**
 * Tallies how the page stands, above the cards:
 *
 *   tally(1, 1) → "1 notification answers your comments · on 1 lead activity"
 *   tally(9, 4) → "9 notifications answer your comments · on 4 lead activities"
 */
export function tally(answers: number, activities: number): string {
	return `${describeAnswers(answers)} · on ${describeLeadActivities(activities)}`;
}

/**
 * Explains why there is no card to show:
 *
 *   explainEmpty(0) → "When someone reacts to or replies to your comments on your leads' posts, …"
 *   explainEmpty(1) → "1 notification answers your comments, not on a lead's activity."
 *   explainEmpty(3) → "3 notifications answer your comments, none on a lead's activity."
 */
export function explainEmpty(answers: number): string {
	if (answers === 0) {
		return "When someone reacts to or replies to your comments on your leads' posts, those notifications show here with the post.";
	}
	if (answers === 1) return "1 notification answers your comments, not on a lead's activity.";
	return `${describeAnswers(answers)}, none on a lead's activity.`;
}

/** Describes how many notifications answer the user's comments: "1 notification answers …". */
function describeAnswers(answers: number): string {
	if (answers === 1) return "1 notification answers your comments";
	return `${answers} notifications answer your comments`;
}

/** Describes how many lead activities: "1 lead activity", "4 lead activities". */
function describeLeadActivities(count: number): string {
	if (count === 1) return "1 lead activity";
	return `${count} lead activities`;
}

/**
 * Asks the app for the activities of the comments the notifications answer; none to ask for
 * when they answer none.
 */
async function askForCards(answers: number, comments: string[]): Promise<Shown> {
	if (comments.length === 0) return { state: "ready", answers, cards: [] };
	const cards = await safe(() => desktop().activitiesForComments(comments));
	if (cards.errored()) return { state: "failed", error: cards.error().message };
	return { state: "ready", answers, cards: cards.unwrap() };
}

/**
 * Follows the notifications page in tab `tabId`: read now and every REREAD_MS after, the app
 * asked again each time the comments it lists change, and as soon as the service worker records
 * something (record.ts: the responses it reads from this same page, among others), without the
 * skeleton in between. Asks nothing of an app that does not work with this extension's version.
 * `retry` starts over from the skeleton.
 */
export function useNotified(tabId: number) {
	const [shown, setShown] = useState<Shown>({ state: "loading" });
	const [retryCount, setRetryCount] = useState(0);

	const retry = useCallback(() => {
		setShown({ state: "loading" });
		setRetryCount((count) => count + 1);
	}, []);

	// biome-ignore lint/correctness/useExhaustiveDependencies: `retryCount` is what starts it over.
	useEffect(() => {
		let isMounted = true;
		let rereadTimer: ReturnType<typeof setInterval> | undefined;
		let stopListening: (() => void) | undefined;
		/** The comments last asked about, as one key; null before the first ask. */
		let askedCommentsKey: string | null = null;

		/** Reads the page, and asks the app when its comments changed, or always when forced. */
		const readPage = async (isForced: boolean) => {
			const page = await snapshot(tabId);
			if (!page || !isMounted) return;
			const notifications = readNotifications(page.html, page.takenAt);
			const comments = listAnsweredComments(notifications);
			const commentsKey = JSON.stringify(comments);
			if (!isForced && commentsKey === askedCommentsKey) return;
			askedCommentsKey = commentsKey;
			const nextShown = await askForCards(notifications.length, comments);
			if (isMounted) setShown(nextShown);
		};

		/** Reads the page once the app is known to work with this extension, then follows it. */
		const startReading = async () => {
			const blockedShown = await blocked();
			if (!isMounted) return;
			if (blockedShown) return setShown(blockedShown);
			await readPage(true);
			if (!isMounted) return;
			rereadTimer = setInterval(() => void readPage(false), REREAD_MS);
			stopListening = onEngaged(() => void readPage(true));
		};
		void startReading();

		return () => {
			isMounted = false;
			clearInterval(rereadTimer);
			stopListening?.();
		};
	}, [tabId, retryCount]);

	return { shown, retry };
}
