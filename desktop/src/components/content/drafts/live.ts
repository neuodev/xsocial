import { fillShared, type Room, replaceShared, type Shared } from "@xsocial/ui";
import { useEffect } from "react";

import type { Publication, PublicationChange } from "@/api";
import { EMPTY_SEED, type Written, writtenOf } from "@/components/content/drafts/draft";
import {
	isOutside,
	keepSave,
	type Live,
	sharedOf as partOf,
	useLive as useItem,
} from "@/live/item";

// A saved draft written live by everyone who has it open (live/item.ts): its room's copy holds
// its text, its first comment and its channels, which its editors share. What is saved to
// Publora is the copy as each window has it, every window saving as it changes (saving.ts):
//
//   Jane types "Hi"  → her copy, then everyone's → each window's draft written "Hi" → saved
//   Claude rewrites it through the routes → Publora read again → the keeper's window finds a
//     text no window saved, and puts it in the copy, for everyone
//
// A new draft is written alone: it is shared from the next time it is opened, once saved.

export type { Live };

// The parts of a draft's copy.
const CONTENT = "content";
const FIRST_COMMENT = "firstComment";
// The channels picked, as a set: an id kept is picked, so two members picking at once both
// stay.
const CHANNELS = "channels";

// The room of the saved draft `start` (none for a new one), filled from what is `written` here
// when this window keeps it; null until the room and the team are known.
export function useLive(start: Publication | null, written: () => Written): Live | null {
	const item = start === null ? null : { kind: "publication" as const, id: start.id };
	return useItem(item, (doc) => fillDraft(doc, written()));
}

// A part of the draft's copy, for its editor (editor/field.tsx); none for a draft written alone.
export function sharedOf(live: Live | null, field: "content" | "firstComment"): Shared | undefined {
	return partOf(live, field);
}

// Notes a change on its way to Publora as the room's own save, before it goes.
export function noteSaving(live: Live | null, change: PublicationChange) {
	if (live === null) return;
	const { doc } = live.room;
	doc.transact(() => {
		if (change.content !== undefined) keepSave(live.room, CONTENT, change.content);
		if (change.firstComment !== undefined) keepSave(live.room, FIRST_COMMENT, change.firstComment);
	});
}

// What Publora has now (`latest`), read again, taken into the copy by the keeper alone when it
// holds a text that differs from the copy's and that no window of the room saved: an outside
// edit (Claude's). Every window's own saves, landing in any order, are known, and left.
export function takeOutside(live: Live | null, latest: Publication, written: Written) {
	if (live === null || !live.room.keeps) return;
	// Publora's post as the composer holds one: its first comment "" for none.
	const theirs = writtenOf(latest, EMPTY_SEED);
	if (isOutside(live.room, CONTENT, theirs.content, written.content)) {
		replaceShared(live.room.doc, CONTENT, "post", theirs.content);
	}
	if (isOutside(live.room, FIRST_COMMENT, theirs.firstComment, written.firstComment)) {
		replaceShared(live.room.doc, FIRST_COMMENT, "post", theirs.firstComment);
	}
}

// The channels picked in the room, as they change, told to `onPicked` (theirs and this
// window's alike); and how to pick here: the set made `picked`.
export function useSharedChannels(
	live: Live | null,
	onPicked: (picked: string[]) => void,
): ((picked: string[]) => void) | null {
	const room = live === null ? null : live.room;
	useEffect(() => {
		if (room === null) return;
		const channels = room.doc.getMap<boolean>(CHANNELS);
		const told = () => onPicked([...channels.keys()]);
		channels.observe(told);
		return () => channels.unobserve(told);
	}, [room, onPicked]);
	if (room === null) return null;
	return (picked) => pickIn(room, picked);
}

// Fills an empty copy from what is written here: the keeper's, once for the room.
function fillDraft(doc: Room["doc"], written: Written) {
	fillShared(doc, CONTENT, "post", written.content);
	fillShared(doc, FIRST_COMMENT, "post", written.firstComment);
	const channels = doc.getMap<boolean>(CHANNELS);
	for (const id of written.channels) channels.set(id, true);
}

// Makes the room's channels `picked`: those not among them taken out, the new ones put in.
function pickIn(room: Room, picked: string[]) {
	const channels = room.doc.getMap<boolean>(CHANNELS);
	room.doc.transact(() => {
		for (const id of [...channels.keys()]) if (!picked.includes(id)) channels.delete(id);
		for (const id of picked) if (!channels.has(id)) channels.set(id, true);
	});
}
