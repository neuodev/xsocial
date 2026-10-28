import { safe } from "@xsocial/common";
import { fillTree, type Room, treeOf, useLatest, writeTree } from "@xsocial/ui";
import { useEffect } from "react";
import type { z } from "zod";

import { isOutside, keepSave, type Live, lastSave } from "@/live/item";

// A strategy written live by everyone with it open (the org's by its admins, a member's by
// them in each of their windows): its room's copy holds it as a tree (@xsocial/ui's
// live/tree.ts), each section a map, each list an array, each text a text, so two members'
// edits merge, even typed in one line at once. The form shows the copy (`onShared`) and writes
// its changes into it (`write`); each window saves the draft as it edits, as before, noting
// it as the room's own (`saving`); a draft read again that no window of the room saved (the
// agent's `set_org_strategy_item`) is taken in by the keeper, as what changed from the room's
// last save, so the members' edits since stay (`outside`).
//
//   Jane types in the one-liner   → her copy, then Omar's form shows it, letter by letter
//   Omar adds an audience         → both hold it, and Jane's line
//   the agent sets the category   → read again by the keeper → the category, in everyone's form

// The part of the copy that holds the strategy.
const STRATEGY = "strategy";

export type SharedStrategy<T> = {
	// Writes the form's change from `before` to `after` into the copy, for everyone.
	write: (before: T, after: T) => void;
	// Notes a draft on its way to be saved as the room's own.
	saving: (strategy: T) => void;
	// A draft read again: an outside edit, taken into the copy by the keeper.
	outside: (incoming: T) => void;
};

// Fills an empty copy with `strategy`: the keeper's, once for the room (`useLive`'s fill).
export function fillStrategy(doc: Room["doc"], strategy: object) {
	fillTree(doc.getMap(STRATEGY), strategy);
}

// The strategy in `live`'s room, read by `schema` and told to `onShared` as it changes (another
// member's edit, the room caught up); null with no room, or until it caught up: the form is its
// own meanwhile.
export function useSharedStrategy<T extends object>(
	live: Live | null,
	schema: z.ZodType<T>,
	onShared: (strategy: T) => void,
): SharedStrategy<T> | null {
	const room = caughtUp(live);
	const telling = useLatest(onShared);

	useEffect(() => {
		if (room === null) return;
		const tree = room.doc.getMap<unknown>(STRATEGY);
		const read = () => {
			const shared = schema.safeParse(treeOf(tree));
			if (shared.success) telling.current(shared.data);
		};
		read();
		tree.observeDeep(read);
		return () => tree.unobserveDeep(read);
	}, [room, schema, telling]);

	if (room === null) return null;
	const tree = room.doc.getMap<unknown>(STRATEGY);
	return {
		write: (before, after) => writeTree(tree, before, after),
		saving: (strategy) => keepSave(room, STRATEGY, JSON.stringify(strategy)),
		outside: (incoming) => {
			if (!room.keeps) return;
			const now = schema.safeParse(treeOf(tree));
			if (!now.success) return;
			if (!isOutside(room, STRATEGY, JSON.stringify(incoming), JSON.stringify(now.data))) return;
			// What the outside edit changed, from what the room last saved (which it was made on).
			const base = baseOf(lastSave(room, STRATEGY), schema) ?? now.data;
			writeTree(tree, base, incoming);
		},
	};
}

// The room, once it caught up; null before, or with none.
function caughtUp(live: Live | null): Room | null {
	if (live === null || !live.ready) return null;
	return live.room;
}

// The room's last save, read by `schema`; null for none, or one that doesn't read.
function baseOf<T>(saved: string | null, schema: z.ZodType<T>): T | null {
	if (saved === null) return null;
	const json = safe((): unknown => JSON.parse(saved));
	if (json.errored()) return null;
	const parsed = schema.safeParse(json.unwrap());
	if (!parsed.success) return null;
	return parsed.data;
}
