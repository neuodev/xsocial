import { type ActivityCard, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { onEngaged } from "@/messages";
import { commentsOf, notificationsIn } from "@/notifications";
import { type Blocked, blocked, desktop } from "@/panel/connection";
import { snapshot } from "@/snapshot";

// What the panel shows beside LinkedIn's notifications page: the leads' activities the user's
// comments are on, for the notifications the page lists that answer those comments.
//
// | state      | meaning                                                  | panel shows             |
// | ---------- | -------------------------------------------------------- | ----------------------- |
// | `loading`  | reading the page, asking the app, the first time         | skeletons of the cards  |
// | `ready`    | `answers` notifications answer the user's comments; `cards` the activities of those the app has | one card each |
// | `failed`   | the app could not be reached, or it refused              | the reason, "Try again" |
// | `outdated` | this extension is not the app's version                  | how to update it        |
export type Shown =
	| { state: "loading" }
	| { state: "ready"; answers: number; cards: ActivityCard[] }
	| Blocked;

// How often the page is read again: LinkedIn adds notifications as the user scrolls, and the
// bell's new ones, without loading a page.
const REREAD_MS = 2000;

// How the page stands, above the cards:
//
//   tally(1, 1) → "1 notification answers your comments · on 1 lead activity"
//   tally(9, 4) → "9 notifications answer your comments · on 4 lead activities"
export function tally(answers: number, activities: number): string {
	return `${told(answers)} · on ${leadActivities(activities)}`;
}

// Why there is no card to show:
//
//   emptyWhy(0) → "When someone reacts to or replies to your comments on your leads' posts, …"
//   emptyWhy(1) → "1 notification answers your comments, not on a lead's activity."
//   emptyWhy(3) → "3 notifications answer your comments, none on a lead's activity."
export function emptyWhy(answers: number): string {
	if (answers === 0) {
		return "When someone reacts to or replies to your comments on your leads' posts, those notifications show here with the post.";
	}
	if (answers === 1) return "1 notification answers your comments, not on a lead's activity.";
	return `${told(answers)}, none on a lead's activity.`;
}

function told(answers: number): string {
	if (answers === 1) return "1 notification answers your comments";
	return `${answers} notifications answer your comments`;
}

function leadActivities(count: number): string {
	if (count === 1) return "1 lead activity";
	return `${count} lead activities`;
}

// The activities of the comments the notifications answer; none to ask for when they answer
// none.
async function answered(answers: number, comments: string[]): Promise<Shown> {
	if (comments.length === 0) return { state: "ready", answers, cards: [] };
	const cards = await safeAsync(() => desktop().activitiesForComments(comments));
	if (cards.errored()) return { state: "failed", error: cards.error().message };
	return { state: "ready", answers, cards: cards.unwrap() };
}

// The notifications page in tab `tabId`: read now and every REREAD_MS after, the app asked
// again each time the comments it lists change, and as soon as the service worker records
// something (record.ts: the responses it reads from this same page, among others), without the
// skeleton in between. Asks nothing of an app that does not work with this extension's version.
// `retry` starts over from the skeleton.
export function useNotified(tabId: number) {
	const [shown, setShown] = useState<Shown>({ state: "loading" });
	const [attempt, setAttempt] = useState(0);

	const retry = useCallback(() => {
		setShown({ state: "loading" });
		setAttempt((count) => count + 1);
	}, []);

	// biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` is what starts it over.
	useEffect(() => {
		let current = true;
		let timer: ReturnType<typeof setInterval> | undefined;
		let stopListening: (() => void) | undefined;
		// The comments last asked about, as one key; null before the first ask.
		let asked: string | null = null;

		// Reads the page, and asks the app when its comments changed, or always when `again`.
		const read = async (again: boolean) => {
			const page = await snapshot(tabId);
			if (!page || !current) return;
			const notified = notificationsIn(page.html, page.takenAt);
			const comments = commentsOf(notified);
			const key = JSON.stringify(comments);
			if (!again && key === asked) return;
			asked = key;
			const next = await answered(notified.length, comments);
			if (current) setShown(next);
		};

		const start = async () => {
			const stop = await blocked();
			if (!current) return;
			if (stop) return setShown(stop);
			await read(true);
			if (!current) return;
			timer = setInterval(() => void read(false), REREAD_MS);
			stopListening = onEngaged(() => void read(true));
		};
		void start();

		return () => {
			current = false;
			clearInterval(timer);
			stopListening?.();
		};
	}, [tabId, attempt]);

	return { shown, retry };
}
