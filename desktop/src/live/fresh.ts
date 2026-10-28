import { safe } from "@xsocial/common";
import { useEffect, useState } from "react";
import type { z } from "zod";

import type { Live } from "@/live/item";

// An item's attributes written live (an issue's status, its labels, project and parent; an
// idea's tags; a project's lead and dates): its room's copy holds the freshest of the item any
// window has had back from a save, and each window shows whichever is newer, that or what it
// loaded, by the server's clock (`updatedAt`). So a change shows for everyone as its save comes
// back, without waiting for each window to read the item again, and nothing in the copy ever
// stands over a later edit:
//
//   Jane sets the status → her save answers the issue at 10:00:05 → put in the copy → Omar's
//     window, which loaded it at 10:00:01, shows hers at once
//   Claude sets it later → read again, 10:02:00 → newer than the copy's: shown
//   two members, two attributes at once → the server answers the second with both, later
//
// The copy holds the item as the server answered it (its labels and project spelled out, which
// a window couldn't make from a change alone), as JSON, read back by the item's strict schema:
// one that doesn't read is left out.

// An item as the server answers it, stamped by its clock.
type Stamped = { id: string; updatedAt: number };

// Where the copy holds the freshest item.
const ITEM = "item";
const LATEST = "latest";

// Whichever of two answers for one item is newer: `saved` (loaded) on a tie, or with none.
//
// | saved at | shared at  | shown  |
// | -------- | ---------- | ------ |
// | 10:00:01 | 10:00:05   | shared |
// | 10:02:00 | 10:00:05   | saved  |
// | 10:00:05 | 10:00:05   | saved  |
// | 10:00:01 | (another item's, or none) | saved |
export function newest<T extends Stamped>(saved: T, shared: T | null): T {
	if (shared === null || shared.id !== saved.id) return saved;
	if (shared.updatedAt > saved.updatedAt) return shared;
	return saved;
}

// The item to show, from `saved` (what the page loaded) and the room's copy, and how to share a
// save's answer: in the copy, for everyone, and here at once (also with no room yet).
//
//   const [issue, answered] = useFresh(live, loaded, IssueSchema);
//   save: answered(await api.updateIssue({ key, change }))
export function useFresh<T extends Stamped>(
	live: Live | null,
	saved: T,
	schema: z.ZodType<T>,
): [T, (answer: T) => void] {
	const room = live === null ? null : live.room;
	// The freshest answer heard, here or from the copy.
	const [heard, setHeard] = useState<T | null>(null);

	// The copy's, as it changes (another window's save answered), and as the room opens.
	useEffect(() => {
		if (room === null) return;
		const item = room.doc.getMap<string>(ITEM);
		const read = () => {
			const shared = itemOf(item.get(LATEST), schema);
			if (shared !== null) setHeard((before) => newer(before, shared));
		};
		read();
		item.observe(read);
		return () => item.unobserve(read);
	}, [room, schema]);

	// An answer coming back after its page closed (the save waiting as its editor went) finds
	// the room's copy gone: it is shared no more.
	const answered = (answer: T) => {
		setHeard((before) => newer(before, answer));
		if (room === null || room.doc.isDestroyed) return;
		const item = room.doc.getMap<string>(ITEM);
		const shared = itemOf(item.get(LATEST), schema);
		if (newer(shared, answer) === answer) item.set(LATEST, JSON.stringify(answer));
	};

	return [newest(saved, heard), answered];
}

// The newer of what was heard before and `next`, which wins a tie (a later answer for the same
// moment), and over another item's.
function newer<T extends Stamped>(before: T | null, next: T): T {
	if (before === null || before.id !== next.id) return next;
	if (before.updatedAt > next.updatedAt) return before;
	return next;
}

// The item the copy holds, read by `schema`; null for none, or one that doesn't read.
function itemOf<T>(text: string | undefined, schema: z.ZodType<T>): T | null {
	if (text === undefined) return null;
	const json = safe((): unknown => JSON.parse(text));
	if (json.errored()) return null;
	const parsed = schema.safeParse(json.unwrap());
	if (!parsed.success) return null;
	return parsed.data;
}
