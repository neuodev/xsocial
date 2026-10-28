import type { LiveItem } from "@xsocial/common";
import { type Fill, type Room, type Shared, tintColorOf, type Writer } from "@xsocial/ui";

import type { Team } from "@/components/issues/people";
import { loadedTeam, useOwnTeam } from "@/components/issues/team";
import { useRoom } from "@/hooks/room";

// An item written live by everyone who has it open (docs/live.md): its room's copy holds what
// its editors share, each member's caret shown in the others'. What is saved is the copy as each
// window has it, every window saving as it changes, so the last save to land holds the last
// edit. An edit from outside the room (Claude's, through the routes) is told apart from the
// room's own by the saves the room keeps: the keeper's window, reading the item again, finds a
// text no window of the room saved, and puts it in the copy, for everyone:
//
//   Jane types "Hi"  → her copy, then everyone's → each window saves "Hi", noted (`keepSave`)
//   Claude rewrites it → the item read again → the keeper finds a text not noted (`isOutside`)
//     and replaces the copy's with it

// The item's room, and who writes in it here.
export type Live = { room: Room; ready: boolean; writer: Writer };

// The texts the room's windows saved, the latest kept, by part.
const SAVES = "saves";
const KEPT_SAVES = 20;

// The room of `item` (none for an item not made yet), filled by `fill` from the item as saved
// when this window keeps it; null until the room and the team are known.
export function useLive(item: LiveItem | null, fill: Fill): Live | null {
	const team = loadedTeam(useOwnTeam());
	const live = useRoom(item, fill);
	const writer = writerOf(team);
	if (live === null || writer === null) return null;
	return { ...live, writer };
}

// A part of the item's copy, for its editor; none for an item written alone.
export function sharedOf(live: Live | null, field: string): Shared | undefined {
	if (live === null) return undefined;
	const { room, ready, writer } = live;
	return { doc: room.doc, awareness: room.awareness, field, ready, writer };
}

// Keeps `text` among `part`'s latest saves, the oldest dropped past `KEPT_SAVES`: noted as the
// room's own before it goes. Not once the room closed: the save waiting as its page went goes
// out after the room is gone (its copy destroyed), with no one left to tell.
export function keepSave(room: Room, part: string, text: string) {
	if (room.doc.isDestroyed) return;
	const saves = room.doc.getArray<string>(`${SAVES}:${part}`);
	saves.push([text]);
	if (saves.length > KEPT_SAVES) saves.delete(0, saves.length - KEPT_SAVES);
}

// The last of `part`'s saves noted in the room; null before any.
export function lastSave(room: Room, part: string): string | null {
	const last = room.doc.getArray<string>(`${SAVES}:${part}`).toArray().at(-1);
	if (last === undefined) return null;
	return last;
}

// Whether the item's `latest` text for `part`, read again, came from outside the room: not what
// the copy holds `now`, and none of the room's saves.
//
// | latest  | now     | saves         | outside |
// | ------- | ------- | ------------- | ------- |
// | "Hi"    | "Hi"    | []            | no      |
// | "Hi"    | "Hi you" | ["Hi"]       | no: a save of the room, overtaken |
// | "Hello" | "Hi"    | ["Hi"]        | yes: Claude's |
export function isOutside(room: Room, part: string, latest: string, now: string): boolean {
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
