import type { LiveItem } from "@xsocial/common";
import { type Fill, Room, useLatest } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { hearPresence, roomWire } from "@/live/wire";

// An item's room, for the editors of its page to share (@xsocial/ui's live/room.ts): opened
// as the page shows the item, closed as it goes, and told who has what open, so a member's
// cursor leaves its editors as they leave. `fill` fills an empty room from the item as saved,
// when this window keeps it; it is read as it is called, so it fills with what the page has
// then. Null with no item (a draft not yet made), and until the room is made.
//
//   const live = useRoom({ kind: "publication", id: "p1" }, fill);
//   live?.ready   → true once caught up with the room: its editors may be typed in
export function useRoom(item: LiveItem | null, fill: Fill): { room: Room; ready: boolean } | null {
	const filling = useLatest(fill);
	const [room, setRoom] = useState<Room | null>(null);
	const [ready, setReady] = useState(false);
	// The item by its parts, so a page passing a new object of the same item keeps its room.
	const kind = item === null ? null : item.kind;
	const id = item === null ? null : item.id;

	useEffect(() => {
		if (kind === null || id === null) return;
		// Its own turn on the window's socket, which has one item open at a time (`roomWire`).
		const { wire, done } = roomWire();
		const made = new Room({ kind, id }, wire, (doc) => filling.current(doc));
		setRoom(made);
		setReady(made.ready);
		const unwatch = made.watch(() => setReady(made.ready));
		const unhear = hearPresence((members) => made.present(members));
		return () => {
			unwatch();
			unhear();
			made.close();
			done();
			setRoom(null);
			setReady(false);
		};
	}, [kind, id, filling]);

	if (room === null) return null;
	return { room, ready };
}
