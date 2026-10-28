import { type LiveItem, type Presence, safeAsync } from "@xsocial/common";
import { useSyncExternalStore } from "react";

import { api } from "@/api";
import { hearPresence } from "@/live/wire";

// Who of the org has what open (docs/live.md), for their avatars on it: on its page, and on its
// row or card in a list. The window keeps one record of it, for every screen: read from the app
// as the first screen needs it (`presences`, what it last heard), then kept up as the object says
// who has what open (`monitor-presence`, the whole org each time), with who is signed in here,
// whom the avatars leave out.
//
//   Jane opens #42 → the object tells everyone → Omar's issues list shows (J) on #42's row

// The org's presence as last heard, and who is signed in here; null until known.
type Heard = { members: Presence[]; me: string | null };

let record: Heard = { members: [], me: null };
const watchers = new Set<() => void>();
// Stops hearing, once no screen watches; null while not hearing.
let stop: (() => void) | null = null;

// Sets the record and tells every screen watching it.
function set(next: Heard) {
	record = next;
	for (const watcher of watchers) watcher();
}

// Starts hearing for the first screen: what the app last heard and who is signed in, then each
// change. A failed read leaves no one shown, until the next change says.
function start() {
	stop = hearPresence((members) => set({ ...record, members }));
	void safeAsync(async () => {
		const [members, account] = await Promise.all([api.presences(), api.account()]);
		const me = account.state === "signed-in" ? account.user.id : null;
		set({ members, me });
	});
}

function watch(watcher: () => void): () => void {
	watchers.add(watcher);
	if (stop === null) start();
	return () => {
		watchers.delete(watcher);
		if (watchers.size > 0 || stop === null) return;
		stop();
		stop = null;
	};
}

// The other members who have `item` open, each once, in the order the object names them; none
// for no item (a draft not yet made).
export function useViewers(item: LiveItem | null): Presence[] {
	const now = useSyncExternalStore(watch, () => record);
	if (item === null) return [];
	return othersOn(now.members, item, now.me);
}

// The members other than `me` who have `item` open, each once: a member in two windows on it
// shows once.
//
// | members (who: item)                | item | me   | others      |
// | ---------------------------------- | ---- | ---- | ----------- |
// | jane: i1, omar: i1, sara: i2       | i1   | jane | omar        |
// | omar: i1, omar: i1                 | i1   | jane | omar (once) |
// | jane: i1                           | i1   | null | jane        |
export function othersOn(members: Presence[], item: LiveItem, me: string | null): Presence[] {
	const seen = new Set<string>();
	return members.filter((each) => {
		if (each.member === me || seen.has(each.member)) return false;
		if (each.item.kind !== item.kind || each.item.id !== item.id) return false;
		seen.add(each.member);
		return true;
	});
}
