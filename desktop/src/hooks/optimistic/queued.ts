import type { Part } from "@xsocial/common";
import { createContext, useContext, useOptimistic } from "react";

/**
 * What a composer just sent, before the app answers with the schedules it made (AGENTS.md, React:
 * every action is optimistic): its parts, shown at once under the activity's Scheduled as
 * "Queued" (or "Sending now…", posted now: `sending`), without the times the app paces them at,
 * until the list loads again with them.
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
 * Shows what a composer sent as queued, until the list loads again; called inside the
 * composer's `startTransition`. Null outside an activity that shows its schedules (the Feed's
 * cards), where nothing shows until the app answers.
 */
export type Queue = (queued: Queued) => void;

/** The `Queue` of the activity the composer is on, provided by the activity open (`useQueued`). */
export const QueueContext = createContext<Queue | null>(null);

/** The activity's `Queue`, for its composer; null outside one that shows its schedules. */
export function useQueue(): Queue | null {
	return useContext(QueueContext);
}

/**
 * What the activity's composer sent and the app has not answered for, each shown at once and held
 * until the transition it was queued in ends (the composer's, which awaits the list's reload), and
 * the `Queue` that adds one, to provide its composer through `QueueContext`.
 *
 * | composer        | while the app answers    | after the reload        | after a refusal |
 * | --------------- | ------------------------ | ----------------------- | --------------- |
 * | schedules like  | 👍 Reacts with Like Queued | 👍 Reacts with Like in 12 min. | (nothing)       |
 */
export function useQueued(): [Queued[], Queue] {
	return useOptimistic<Queued[], Queued>([], (now, queued) => [...now, queued]);
}
