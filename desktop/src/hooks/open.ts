import { useEffect, useRef, useState } from "react";

import { movedFrom, openOf } from "@/components/feed/queue";

// Which item of a list beside its detail is open, Linear's Inbox (the To review inbox, Runs):
// the first at first; a click opens another (`onOpen`), and J or ↓, K or ↑ move down and up the
// list while the typing is not in a field. Once the one open leaves the list, the one after it
// opens in its place (queue.ts). `ids` are the list's, in order.
//
//   const [open, onOpen] = useOpenItem(cards.map((card) => card.activity.id));
export function useOpenItem(ids: string[]): [string | null, (id: string) => void] {
	const [wanted, setWanted] = useState<string | null>(null);
	const at = useRef(0);
	const open = openOf(ids, wanted, at.current);

	// Where the one open stands, for the one after it to open in its place once it leaves.
	useEffect(() => {
		if (open !== null) at.current = ids.indexOf(open);
	});

	// J and K, ↓ and ↑, move through the list, unless the typing is in a field (a comment).
	useEffect(() => {
		function keys(event: KeyboardEvent) {
			if (typing(event.target) || event.metaKey || event.ctrlKey || event.altKey) return;
			const step = STEPS.get(event.key);
			if (step === undefined) return;
			event.preventDefault();
			setWanted(movedFrom(ids, open, step));
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	});

	return [open, setWanted];
}

// How far each key moves the open item.
const STEPS = new Map([
	["j", 1],
	["ArrowDown", 1],
	["k", -1],
	["ArrowUp", -1],
]);

// Whether a key goes to a field being typed in, rather than to the list.
function typing(target: EventTarget | null): boolean {
	if (!(target instanceof HTMLElement)) return false;
	return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}
