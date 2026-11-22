import type { MemberVisits } from "@xsocial/common";
import { useSyncExternalStore } from "react";

import { leadUrl } from "@/linkedin";
import { openForXsocial, type XsocialOpen } from "@/opening";
import { describeOverLimit, isOverDayLimit } from "@/panel/counts";

/**
 * Every page the side panel opens, its views' and its agent's, goes through `openFromPanel`
 * (docs/visits.md §6), which keeps the visits strip true to them:
 *
 * - A profile opened adds itself to the strip's count at once, as a pending open, until a read
 *   of the app's counts begun [`SETTLE_MS`] after it, which includes it by then.
 * - Over the day's limit (the app's count with the pending opens), a profile asks first, in a
 *   small confirm (`OverLimitConfirm`), at most once every [`CONFIRM_EVERY_MS`] while the panel
 *   is open.
 *
 * Only profiles weigh against the limits, so posts, companies and searches open at once, as
 * they always did.
 */

/**
 * How long after an open the app's count includes it, in milliseconds: the service worker sends
 * its visits within 10 seconds (visits.ts, `BATCH_EVERY_MS`), and the app passes them on at once.
 */
const SETTLE_MS = 15_000;

/** How long a "yes, open anyway" holds before the next profile over the limit asks again: 1 hour. */
const CONFIRM_EVERY_MS = 60 * 60 * 1000;

/** The visits the strip last read from the app; null before its first answer. */
let latestVisits: MemberVisits | null = null;
/** When each profile the panel opened, not counted by the app yet, was opened, in milliseconds. */
let pendingOpenTimes: number[] = [];
/** When the member last said to open anyway; null before they ever did. */
let confirmedAt: number | null = null;

/** The confirm showing: what it asks, and how its answer is given; null while none shows. */
export type OpenQuestion = { text: string; answer: (shouldOpen: boolean) => void };
let openQuestion: OpenQuestion | null = null;

/** What re-renders the strip and the confirm when the pending opens or the question change. */
const listeners = new Set<() => void>();

/** Tells every listener that something changed. */
function emit() {
	for (const listener of listeners) listener();
}

/** Adds `listener` to those told of each change, and returns how to remove it. */
function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}

/**
 * Keeps the visits the strip just read, begun at `readStartedAt`, and drops the pending opens
 * they include: those opened [`SETTLE_MS`] or more before the read began.
 */
export function rememberVisits(visits: MemberVisits, readStartedAt: number) {
	latestVisits = visits;
	pendingOpenTimes = pendingOpenTimes.filter((openedAt) => openedAt > readStartedAt - SETTLE_MS);
	emit();
}

/** Returns how many profiles the panel opened that the app's count doesn't include yet. */
export function usePendingOpens(): number {
	return useSyncExternalStore(subscribe, () => pendingOpenTimes.length);
}

/** Returns the confirm to show, or null while none waits for an answer. */
export function useOpenQuestion(): OpenQuestion | null {
	return useSyncExternalStore(subscribe, () => openQuestion);
}

/**
 * Opens `open.url` for the panel (opening.ts), asking first when it is a profile and the
 * account is over the day's limit, unless the member said to open anyway within the last hour.
 * A profile opened counts at once in the strip.
 */
export async function openFromPanel(open: XsocialOpen): Promise<void> {
	const isProfile = leadUrl(open.url) !== null;
	const question = isProfile ? findQuestionFirst(Date.now()) : null;
	if (question !== null) {
		const shouldOpen = await askToOpen(question);
		if (!shouldOpen) return;
		confirmedAt = Date.now();
	}
	await openForXsocial(open);
	if (!isProfile) return;
	pendingOpenTimes = [...pendingOpenTimes, Date.now()];
	emit();
}

/**
 * Finds what a profile opened at `now` asks first, or null when it opens at once: it asks while
 * the app's count with the pending opens is at or over the day's limit, unless the member said
 * to open anyway within the hour.
 */
function findQuestionFirst(now: number): string | null {
	if (latestVisits === null) return null;
	if (!isOverDayLimit(latestVisits, pendingOpenTimes.length)) return null;
	if (confirmedAt !== null && now - confirmedAt < CONFIRM_EVERY_MS) return null;
	return describeOverLimit(latestVisits, pendingOpenTimes.length);
}

/** Shows the confirm asking `text`, and returns whether the member said to open. */
function askToOpen(text: string): Promise<boolean> {
	return new Promise((resolve) => {
		openQuestion = {
			text,
			answer: (shouldOpen) => {
				openQuestion = null;
				emit();
				resolve(shouldOpen);
			},
		};
		emit();
	});
}
