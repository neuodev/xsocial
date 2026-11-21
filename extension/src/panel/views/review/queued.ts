import type { Part } from "@xsocial/common";

/**
 * What a card's composer just sent, before the app answers with the schedules it made (AGENTS.md,
 * React: every action is optimistic): its parts, shown at once under the card's Scheduled as
 * "Queued" (or "Sending now…", posted now: `sending`), without the times the app paces them at,
 * until the list is read again with them, as the desktop window's composer does
 * (desktop/src/hooks/optimistic/queued.ts).
 *
 *   { parts: [reaction like, comment "Well said!"], sending: false }
 *     → 👍 Reacts with Like   Queued
 *       💬 "Well said!"        Queued
 */
export type Queued = {
	/** What it sends, in the order the app schedules it (`partsOf`). */
	parts: Part[];
	/** Whether it was posted now, past the queue, rather than scheduled. */
	sending: boolean;
	/** When it was sent, in milliseconds since the epoch: its lines' key. */
	at: number;
};

/**
 * Shows what the composer sent as queued, until the list is read again; called inside the
 * composer's `startTransition`, which holds it.
 */
export type Queue = (queued: Queued) => void;

/**
 * The queued sends with one more, last: the card's `useOptimistic` reducer.
 *
 *   [] + like queued → [like queued]
 */
export function withQueued(now: Queued[], queued: Queued): Queued[] {
	return [...now, queued];
}

/** Where a queued part stands: sending, posted now; else waiting for its turn. */
export function queuedStanding(sending: boolean): string {
	if (sending) return "Sending now…";
	return "Queued";
}
