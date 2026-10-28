import { changeOf, type Room } from "@xsocial/ui";
import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";

import { isOutside, keepSave, type Live } from "@/live/item";

// A plain text of an item written live in a textarea (a skill's SKILL.md), by everyone with it
// open: its room's copy holds it as one Yjs text, each member's typing written into it as the
// span it changed, so two members typing at once both stay. Another member's edit shows at once,
// the textarea's caret and selection moved with the text around them, never to its end:
//
//   name: brand-carousel|          ← this member's caret
//   Omar types "# Steps" above it  → the text grows above; the caret still after "carousel"
//
// The textarea shows `text` and calls `write` as it changes, its element given as `field` (for
// the caret to be kept). A save is noted as the room's own (`saving`); the item read again with a
// text no window of the room saved (Claude's edit) is taken in by the keeper (`outside`).
export type LivePlain = {
	text: string;
	write: (next: string) => void;
	field: RefObject<HTMLTextAreaElement | null>;
	saving: (text: string) => void;
	outside: (saved: string) => void;
};

// The part of the copy that holds the text.
const PLAIN = "plain";

// Fills an empty copy with `text`: the keeper's, once for the room (`useLive`'s fill).
export function fillPlain(doc: Room["doc"], text: string) {
	doc.getText(PLAIN).insert(0, text);
}

// The text in `live`'s room; null with no room or until it caught up, for the textarea to be
// its own meanwhile.
export function useLivePlain(live: Live | null): LivePlain | null {
	const room = caughtUp(live);
	const field = useRef<HTMLTextAreaElement | null>(null);
	const [text, setText] = useState<string | null>(null);
	// Where the caret and selection go once the textarea shows another member's edit.
	const kept = useRef<{ start: number; end: number } | null>(null);

	useEffect(() => {
		if (room === null) return;
		const shared = room.doc.getText(PLAIN);
		setText(shared.toString());
		const changed = (event: { delta: Delta }, transaction: { local: boolean }) => {
			const element = field.current;
			if (!transaction.local && element !== null && element === document.activeElement) {
				kept.current = {
					start: mapped(event.delta, element.selectionStart),
					end: mapped(event.delta, element.selectionEnd),
				};
			}
			setText(shared.toString());
		};
		shared.observe(changed);
		return () => shared.unobserve(changed);
	}, [room]);

	// The caret put back where another member's edit moved it, once the textarea shows it.
	useLayoutEffect(() => {
		const element = field.current;
		const at = kept.current;
		if (element === null || at === null) return;
		kept.current = null;
		element.setSelectionRange(at.start, at.end);
	});

	if (room === null || text === null) return null;
	const shared = room.doc.getText(PLAIN);
	return {
		text,
		write: (next) => {
			const { at, removed, added } = changeOf(shared.toString(), next);
			room.doc.transact(() => {
				if (removed > 0) shared.delete(at, removed);
				if (added !== "") shared.insert(at, added);
			});
		},
		field,
		saving: (saved) => keepSave(room, PLAIN, saved),
		outside: (saved) => {
			const now = shared.toString();
			if (!room.keeps || !isOutside(room, PLAIN, saved, now)) return;
			const { at, removed, added } = changeOf(now, saved);
			room.doc.transact(() => {
				if (removed > 0) shared.delete(at, removed);
				if (added !== "") shared.insert(at, added);
			});
		},
	};
}

// The room, once it caught up; null before, or with none.
function caughtUp(live: Live | null): Room | null {
	if (live === null || !live.ready) return null;
	return live.room;
}

// A Yjs text's change, as its event tells it: letters kept, put in, or taken out, in order.
type Delta = { retain?: number; insert?: unknown; delete?: number }[];

// Where `at`, a place in the text before `delta`, is after it: moved on by what was put in
// before it, back by what was taken out before it; what is put in right at it goes after it.
//
// | text before   | delta                     | at | after |
// | ------------- | ------------------------- | -- | ----- |
// | "abc"         | insert "xy" at 0          | 2  | 4     |
// | "abc"         | delete 1 at 0             | 2  | 1     |
// | "abc"         | insert "z" at 3           | 2  | 2     |
export function mapped(delta: Delta, at: number): number {
	let before = 0;
	let moved = at;
	for (const step of delta) {
		if (step.retain !== undefined) before += step.retain;
		if (typeof step.insert === "string" && before < at) moved += step.insert.length;
		if (step.delete !== undefined) {
			if (before < at) moved -= Math.min(step.delete, at - before);
			before += step.delete;
		}
	}
	return moved;
}
