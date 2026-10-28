import {
	fillShared,
	type Room,
	replaceShared,
	type Shared,
	tintColorOf,
	type Writer,
} from "@xsocial/ui";
import { useEffect } from "react";

import type { Publication, PublicationChange } from "@/api";
import { EMPTY_SEED, type Written, writtenOf } from "@/components/content/drafts/draft";
import type { Team } from "@/components/issues/people";
import { loadedTeam, useOwnTeam } from "@/components/issues/team";
import { useRoom } from "@/hooks/room";

// A saved draft written live by everyone who has it open (docs/live.md): its room's copy holds
// its text, its first comment and its channels, which its editors share; each member's caret
// shows in the others'. What is saved to Publora is the copy as each window has it, every
// window saving as it changes (saving.ts), so the last save to land holds the last edit:
//
//   Jane types "Hi"  → her copy, then everyone's → each window's draft written "Hi" → saved
//   Claude rewrites it through the routes → Publora read again → the keeper's window finds a
//     text no window saved (`saves`), and puts it in the copy, for everyone
//
// A new draft is written alone: it is shared from the next time it is opened, once saved.

// The parts of a draft's copy.
const CONTENT = "content";
const FIRST_COMMENT = "firstComment";
// The channels picked, as a set: an id kept is picked, so two members picking at once both
// stay.
const CHANNELS = "channels";
// The texts the room's windows sent to Publora, the latest kept, by part: what a read of
// Publora finds that none of them is came from outside the room.
const SAVES = "saves";
const KEPT_SAVES = 20;

// The draft's room, and who writes in it here.
export type Live = { room: Room; ready: boolean; writer: Writer };

// The room of the saved draft `start` (none for a new one), filled from what is `written` here
// when this window keeps it; null until the room and the team are known.
export function useLive(start: Publication | null, written: () => Written): Live | null {
	const team = loadedTeam(useOwnTeam());
	const item = start === null ? null : { kind: "publication" as const, id: start.id };
	const live = useRoom(item, (doc) => fillDraft(doc, written()));
	const writer = writerOf(team);
	if (live === null || writer === null) return null;
	return { ...live, writer };
}

// A part of the draft's copy, for its editor (editor/field.tsx); none for a draft written alone.
export function sharedOf(live: Live | null, field: "content" | "firstComment"): Shared | undefined {
	if (live === null) return undefined;
	const { room, ready, writer } = live;
	return { doc: room.doc, awareness: room.awareness, field, ready, writer };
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
	if (outside(live.room, CONTENT, theirs.content, written.content)) {
		replaceShared(live.room.doc, CONTENT, "post", theirs.content);
	}
	if (outside(live.room, FIRST_COMMENT, theirs.firstComment, written.firstComment)) {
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

// Keeps `text` among `part`'s latest saves, the oldest dropped past `KEPT_SAVES`.
function keepSave(room: Room, part: string, text: string) {
	const saves = room.doc.getArray<string>(`${SAVES}:${part}`);
	saves.push([text]);
	if (saves.length > KEPT_SAVES) saves.delete(0, saves.length - KEPT_SAVES);
}

// Whether Publora's `latest` text for `part` came from outside the room: not what the copy
// holds now, and none of the room's saves.
function outside(room: Room, part: string, latest: string, now: string): boolean {
	if (latest === now) return false;
	return !room.doc.getArray<string>(`${SAVES}:${part}`).toArray().includes(latest);
}

// Who writes here, for the others' carets: the member signed in, named by their email's name
// ("jane" of jane@acme.dev), in their avatar's colour; null until the team is known.
function writerOf(team: Team | null): Writer | null {
	if (team === null || team.me === null) return null;
	const me = team.me;
	const member = team.members.find((each) => each.userId === me);
	if (member === undefined) return null;
	const name = member.email.split("@").at(0) ?? member.email;
	return { member: me, name, color: tintColorOf(me) };
}
